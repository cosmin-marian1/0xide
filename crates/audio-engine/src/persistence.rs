use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Cursor, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};
use shared::plugins::{
    params_in_range, MAX_PLUGIN_INSTANCES, PLUGIN_KIND_COMPRESATURATOR, PLUGIN_KIND_DEBESS,
    PLUGIN_KIND_DENSITY2, PLUGIN_KIND_PURESTDRIVE, PLUGIN_KIND_SPIRAL2, PLUGIN_KIND_TOTAPE6,
    PLUGIN_KIND_TUBE2,
};

use super::*;

const VERSION: u32 = 2;

#[derive(Serialize, Deserialize)]
struct Manifest {
    #[serde(skip_serializing_if = "Option::is_none")]
    checksum: Option<u64>,
    schema_version: u32,
    audio_directory: String,
    bpm: f32,
    next_clip_id: u64,
    tracks: [Option<SavedTrack>; MAX_TRACKS],
    checksums: Vec<u64>,
}

#[derive(Serialize, Deserialize)]
struct SavedTrack {
    id: TrackId,
    name: String,
    kind: TrackKind,
    settings: Settings,
    clips: Vec<SavedClip>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    plugins: Vec<PluginInstanceSettings>,
}

#[derive(Serialize, Deserialize)]
struct SavedClip {
    id: ClipId,
    source: usize,
    range: Range<usize>,
    start: f64,
    name: String,
}

fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}

pub(crate) mod device_order {
    use serde::{de::Error, Deserializer, Serializer};

    use super::*;

    pub(crate) fn serialize<S: Serializer>(
        order: &[Device; 5],
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        order.map(Device::id).serialize(serializer)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<[Device; 5], D::Error> {
        let ids = <[u8; 5]>::deserialize(deserializer)?;
        let order = ids.map(Device::from_id);
        let [Some(a), Some(b), Some(c), Some(d), Some(e)] = order else {
            return Err(D::Error::custom("Invalid device ID"));
        };
        let order = [a, b, c, d, e];
        if !is_valid_order(&order) {
            return Err(D::Error::custom("Invalid device order"));
        }
        Ok(order)
    }
}

impl Engine {
    pub fn save_project(&mut self, path: &Path) -> Result<()> {
        self.drain_recording();
        if self.capture_pending.is_some() {
            return Err("Stop recording before saving the project".into());
        }
        write_project(&self.project, path)
    }

    /// Writes a recovery snapshot without blocking the caller on disk I/O.
    /// Keep one worker per destination and use a separate path from manual saves.
    pub fn autosave_project(&mut self, path: &Path) -> Result<std::thread::JoinHandle<Result<()>>> {
        self.drain_recording();
        let snapshot = self.history_snapshot();
        let path = path.to_owned();
        Ok(std::thread::Builder::new()
            .name("oxide-autosave".into())
            .spawn(move || write_project(&snapshot, &path))?)
    }

    pub fn load_project(&mut self, path: &Path) -> Result<()> {
        self.drain_recording();
        if self.capture_pending.is_some() {
            return Err("Stop recording before opening a project".into());
        }
        let project = read_project(path)?;
        if let Some(active) = &self.active {
            let rate = active.sample_rate;
            let tracks = project.tracks.each_ref().map(|track| {
                Some(
                    track
                        .as_ref()
                        .map(|track| track.renderer(&track.clips, rate)),
                )
            });
            self.update(Control::RestoreTracks {
                tracks,
                reset_transport: true,
                bpm: project.bpm,
            })?;
        }
        self.project = project;
        self.undo.clear();
        self.redo.clear();
        self.initial_seek = 0.0;
        Ok(())
    }
}

fn write_project(project: &Project, path: &Path) -> Result<()> {
    let parent = project_parent(path);
    let audio = parent.join("audio");
    fs::create_dir_all(&audio)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let generation = format!("{}-{stamp}", std::process::id());
    let assets = audio.join(&generation);
    fs::create_dir(&assets)?;
    let staging = parent.join(format!(".0x-{generation}.tmp"));
    let backup_staging = parent.join(format!(".0x-{generation}.bak.tmp"));

    let result = (|| -> Result<()> {
        let mut sources = Vec::new();
        let mut indices = HashMap::new();
        let tracks = project.tracks.each_ref().map(|track| {
            track.as_ref().map(|track| SavedTrack {
                id: track.id,
                name: track.name.clone(),
                kind: track.kind,
                settings: track.settings,
                plugins: track.plugins.clone(),
                clips: track
                    .clips
                    .iter()
                    .map(|clip| {
                        let source =
                            *indices.entry(Arc::as_ptr(&clip.source)).or_insert_with(|| {
                                sources.push(clip.source.as_ref());
                                sources.len() - 1
                            });
                        SavedClip {
                            id: clip.id,
                            source,
                            range: clip.range.clone(),
                            start: clip.start,
                            name: clip.name.to_string(),
                        }
                    })
                    .collect(),
            })
        });
        let mut checksums = Vec::with_capacity(sources.len());
        for (index, source) in sources.into_iter().enumerate() {
            let asset = assets.join(format!("{index}.wav"));
            let mut writer = hound::WavWriter::create(
                &asset,
                hound::WavSpec {
                    channels: 2,
                    sample_rate: source.sample_rate,
                    bits_per_sample: 32,
                    sample_format: hound::SampleFormat::Float,
                },
            )?;
            for &(left, right) in &source.samples {
                writer.write_sample(left)?;
                writer.write_sample(right)?;
            }
            writer.finalize()?;
            File::open(&asset)?.sync_all()?;
            checksums.push(checksum(&fs::read(asset)?));
        }
        sync_directory(&assets)?;
        sync_directory(&audio)?;
        let mut manifest = Manifest {
            checksum: None,
            schema_version: VERSION,
            audio_directory: generation,
            bpm: project.bpm,
            next_clip_id: project.next_clip_id,
            tracks,
            checksums,
        };
        manifest.checksum = Some(checksum(&serde_json::to_vec(&manifest)?));
        let mut file = File::create(&staging)?;
        file.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
        file.sync_all()?;
        drop(file);
        if path.exists() {
            fs::copy(path, &backup_staging)?;
            File::open(&backup_staging)?.sync_all()?;
            fs::rename(&backup_staging, path.with_extension("0x.bak"))?;
            sync_directory(parent)?;
        }
        fs::rename(&staging, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(assets);
        let _ = fs::remove_file(staging);
        let _ = fs::remove_file(backup_staging);
    }
    result?;
    sync_directory(parent)
}

fn project_parent(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn sync_directory(path: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(path)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn read_project(path: &Path) -> Result<Project> {
    let mut manifest: Manifest = serde_json::from_reader(File::open(path)?)?;
    if manifest.checksum.take() != Some(checksum(&serde_json::to_vec(&manifest)?)) {
        return Err("Project manifest checksum mismatch".into());
    }
    if !(1..=VERSION).contains(&manifest.schema_version)
        || !(40.0..=240.0).contains(&manifest.bpm)
        || manifest.audio_directory.is_empty()
        || !manifest
            .audio_directory
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'-')
    {
        return Err("Invalid project manifest or unsupported schema version".into());
    }
    let directory = project_parent(path)
        .join("audio")
        .join(manifest.audio_directory);
    let mut sources = Vec::with_capacity(manifest.checksums.len());
    for (index, expected) in manifest.checksums.into_iter().enumerate() {
        let bytes = fs::read(directory.join(format!("{index}.wav")))?;
        if checksum(&bytes) != expected {
            return Err("Project audio checksum mismatch".into());
        }
        let mut reader = hound::WavReader::new(Cursor::new(bytes))?;
        let spec = reader.spec();
        if spec.channels != 2 || spec.sample_rate == 0 || reader.len() & 1 != 0 {
            return Err("Invalid project audio format".into());
        }
        let mut samples = reader.samples::<f32>();
        let mut frames = Vec::new();
        while let Some(left) = samples.next() {
            let frame = (left?, samples.next().ok_or("Incomplete stereo frame")??);
            if !frame.0.is_finite() || !frame.1.is_finite() {
                return Err("Non-finite samples in project audio".into());
            }
            frames.push(frame);
        }
        sources.push(Arc::new(Beat {
            samples: frames,
            sample_rate: spec.sample_rate,
        }));
    }
    let mut track_ids = HashSet::new();
    let mut clip_ids = HashSet::new();
    let mut tracks = std::array::from_fn(|_| None);
    for (slot, saved) in manifest.tracks.into_iter().enumerate() {
        let Some(mut saved) = saved else { continue };
        if !track_ids.insert(saved.id) {
            return Err("Duplicate project track ID".into());
        }
        for plugin in &mut saved.plugins {
            if plugin.kind == PLUGIN_KIND_PURESTDRIVE && plugin.params.len() == 5 {
                // Older preview builds saved four controls from the passthrough placeholder.
                plugin.params.truncate(1);
            } else if plugin.kind == PLUGIN_KIND_DEBESS && plugin.params.len() == 6 {
                // The preview exposed generic de-esser controls on a passthrough.
                plugin.params = shared::plugins::default_params(PLUGIN_KIND_DEBESS).unwrap();
            } else if plugin.kind == PLUGIN_KIND_COMPRESATURATOR && plugin.params.len() == 7 {
                let mix = plugin.params[6];
                plugin.params =
                    shared::plugins::default_params(PLUGIN_KIND_COMPRESATURATOR).unwrap();
                plugin.params[4] = mix;
            } else if plugin.kind == PLUGIN_KIND_TUBE2 && plugin.params.len() == 6 {
                plugin.params = shared::plugins::default_params(PLUGIN_KIND_TUBE2).unwrap();
            } else if matches!(plugin.kind, PLUGIN_KIND_DENSITY2 | PLUGIN_KIND_SPIRAL2)
                && plugin.params.len() == 6
            {
                let mix = plugin.params[4];
                plugin.params = shared::plugins::default_params(plugin.kind).unwrap();
                *plugin.params.last_mut().unwrap() = mix;
            } else if plugin.kind == PLUGIN_KIND_TOTAPE6 && plugin.params.len() == 8 {
                let mix = plugin.params[6];
                plugin.params = shared::plugins::default_params(PLUGIN_KIND_TOTAPE6).unwrap();
                plugin.params[5] = mix;
            }
        }
        let mut plugin_ids = HashSet::new();
        if saved.plugins.len() > MAX_PLUGIN_INSTANCES
            || saved.plugins.iter().any(|plugin| {
                !plugin_ids.insert(plugin.id) || !params_in_range(plugin.kind, &plugin.params)
            })
        {
            return Err("Invalid project plugin rack".into());
        }
        let mut clips = Vec::with_capacity(saved.clips.len());
        for clip in saved.clips {
            let source = sources
                .get(clip.source)
                .ok_or("Missing project audio source")?;
            if !clip_ids.insert(clip.id)
                || clip.id.0 >= manifest.next_clip_id
                || clip.range.start > clip.range.end
                || clip.range.end > source.samples.len()
                || !clip.start.is_finite()
                || clip.start < 0.0
                || clip.start > f64::from(f32::MAX)
            {
                return Err("Invalid project clip".into());
            }
            clips.push(Clip {
                id: clip.id,
                source: Arc::clone(source),
                range: clip.range,
                start: clip.start,
                name: clip.name.into(),
            });
        }
        tracks[slot] = Some(Track {
            id: saved.id,
            name: saved.name,
            kind: saved.kind,
            clips,
            settings: saved.settings,
            plugins: saved.plugins,
        });
    }
    Ok(Project {
        tracks,
        bpm: manifest.bpm,
        next_clip_id: manifest.next_clip_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_round_trip_preserves_export_and_rejects_corruption() -> Result<()> {
        let directory = std::env::temp_dir().join(format!(
            "oxide-project-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&directory)?;
        let result = (|| -> Result<()> {
            let path = directory.join("demo.0x");
            let mut engine = Engine::new();
            engine.send_command(EngineCommand::SetTempo(96.0))?;
            let clip = Clip::new(
                ClipId(0),
                Beat {
                    samples: vec![(0.25, -0.5); 128],
                    sample_rate: 48_000,
                },
                "Recorded take",
            );
            engine.project.tracks[0].as_mut().unwrap().clips.push(clip);
            engine.project.next_clip_id = 1;
            engine.export_wav(&directory.join("before.wav"))?;
            engine.save_project(&path)?;
            let mut legacy: Manifest = serde_json::from_slice(&fs::read(&path)?)?;
            legacy.schema_version = 1;
            legacy.checksum = None;
            legacy.checksum = Some(checksum(&serde_json::to_vec(&legacy)?));
            fs::write(&path, serde_json::to_vec(&legacy)?)?;
            engine.load_project(&path)?;
            assert!(engine.project_snapshot().tracks[0].plugins.is_empty());

            let plugin = PluginInstanceSettings {
                id: 1,
                kind: 107,
                enabled: true,
                params: shared::plugins::default_params(107).unwrap(),
            };
            engine.project.tracks[0]
                .as_mut()
                .unwrap()
                .plugins
                .push(plugin.clone());
            engine.send_command(EngineCommand::SetTempo(100.0))?;
            engine.save_project(&path)?;
            engine.load_project(&path)?;
            assert_eq!(
                engine.project_snapshot().tracks[0].plugins,
                std::slice::from_ref(&plugin)
            );
            engine.project.tracks[0].as_mut().unwrap().plugins[0].params =
                vec![0.0, 50.0, 0.0, 100.0, 0.0];
            let preview = directory.join("preview.0x");
            engine.save_project(&preview)?;
            engine.load_project(&preview)?;
            assert_eq!(engine.project_snapshot().tracks[0].plugins, [plugin]);
            engine.load_project(&path.with_extension("0x.bak"))?;
            assert_eq!(engine.project_snapshot().bpm, 96.0);
            engine.export_wav(&directory.join("after.wav"))?;
            assert_eq!(
                fs::read(directory.join("before.wav"))?,
                fs::read(directory.join("after.wav"))?
            );

            let recovery = directory.join("recovery.0x");
            let worker = engine.autosave_project(&recovery)?;
            engine.send_command(EngineCommand::SetTempo(112.0))?;
            worker.join().map_err(|_| "Autosave worker panicked")??;
            engine.load_project(&recovery)?;
            assert_eq!(engine.project_snapshot().bpm, 96.0);

            let damaged = fs::read_to_string(&path)?.replace("100.0", "120.0");
            fs::write(&path, damaged)?;
            assert!(engine.load_project(&path).is_err());
            assert_eq!(engine.project_snapshot().bpm, 96.0);
            Ok(())
        })();
        fs::remove_dir_all(directory)?;
        result
    }
}
