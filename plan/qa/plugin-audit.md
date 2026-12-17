# QA pentru portarea pluginurilor

Runnerul C++ din `tools/plugin-ref/` compilează fișierele LinuxVST originale într-un executabil local de test. Sursa de referință este [Airwindows, revizia `6d87013`](https://github.com/airwindows/airwindows/tree/6d87013e5091dbc907af7d62ab9451c0afb44b6e/plugins/LinuxVST/src/PurestDrive), licențiată MIT. Buildul 0xide folosește Rust. Runnerul necesită C++20 și `curl`; generatorul și comparatorul folosesc Python 3.

```sh
runner=$(tools/plugin-ref/build.sh PurestDrive)
fixture=crates/dsp/tests/fixtures
"$runner" "$fixture/purest-drive-input.f64le" target/plugin-ref/render.f64le 48000 0.5
python3 tools/plugin-ref/compare.py "$fixture/purest-drive-aw-drive-50.f64le" target/plugin-ref/render.f64le
```

Fișierele conțin perechi stereo intercalate, float64 little-endian. Inputul fixture-ului este zgomot alb determinist, generat cu `python3 tools/plugin-ref/fixtures.py white "$fixture/purest-drive-input.f64le" --frames 64`. Inputul și referința pot fi folosite offline. Pentru un render Rust, convertește eșantioanele la același format și compară cu același script. Pragul implicit este −100 dBFS RMS.

| Plugin | Verificare | Rezultat | Observații |
| --- | --- | --- | --- |
| PurestDrive | Referință C++ vs a doua rulare, 64 cadre la 48 kHz, Drive 0.5 | Diferență zero | SHA-256 referință `a11bae78fb8f572e88e5f4bf79f94188461ad5a91f7c63889e811e53d0ea6fdb` |
| PurestDrive | Sine 1 kHz la −12 dBFS, 480.000 cadre, Drive 0.5 | Aproximativ 0,046% dintr-un nucleu | Măsurare locală pentru procesarea C++, fără I/O |
| PurestDrive | Rust prin `PluginRack` vs fixture Airwindows, Drive 50% | Sub −100 dBFS RMS, zero alocări | 64 de cadre stereo. Rust păstrează liniștea digitală exactă, iar referința C++ introduce zgomot antidenormal la intrări aproape de zero. |
| PurestDrive | Sine 1 kHz, Drive 100%, amplitudine 0,8 | Armonica a treia între 1% și 10% din fundamentală, canalul opus rămâne zero | Test automat DSP |
| DeBess | Rust vs Airwindows at 48 kHz, Intense 80%, Sharp 20%, Depth 40%, Filter 45%, Sense off | Sub −100 dBFS RMS, zero alocări, energie redusă cu peste 20% | Fixture stereo cu zgomot alb determinist, 256 de cadre. |
| Compresaturator | Rust vs Airwindows at 48 kHz, Drive +9 dB, Clamp 75%, Expand 1250, Output 80%, Wet 100% | Sub −100 dBFS RMS și zero alocări | 256 de cadre stereo. Un test separat la ±0,95 verifică reducerea de gain și stabilitatea. |
| Tube2 | Rust vs Airwindows at 96 kHz, Input 80%, Tube 50% | Sub −100 dBFS RMS și zero alocări | 256 de cadre stereo. Rata de 96 kHz testează cele trei etape de mediere ale originalului. |
| Density2 | Rust vs Airwindows at 48 kHz, Density 60%, Highpass 25%, Output 85%, Wet 75% | Sub −100 dBFS RMS și zero alocări | 256 de cadre stereo. |
| Spiral2 | Rust vs Airwindows at 48 kHz, Input 80%, Highpass 30%, Presence 50%, Output 90%, Wet 75% | Sub −100 dBFS RMS și zero alocări | 256 de cadre stereo. |
| Spiral2 | Semnal 9 kHz, bin 21 kHz | Amplitudine peste 0,01 la 48 kHz și sub 0,0001 la 96 kHz | Armonica a treia de 27 kHz se repliază la 21 kHz la 48 kHz. |
| ToTape6 | Rust vs Airwindows at 48 kHz, Input +3 dB, Soften 50%, Head Bump 70%, Flutter 25%, Output 0 dB, Wet 85% | Sub −100 dBFS RMS și zero alocări | 256 de cadre stereo. Flutter-ul este o întârziere variabilă aplicată semnalului wet. |

## Benchmark de catalog

`cargo run -p dsp --example bench_plugin_catalog --release --locked` măsoară procesarea unei instanțe stereo per plugin, 96.000 de cadre la 48 kHz, cu parametrii de catalog implicit. În rularea locală, 19 pluginuri au folosit 0,076–0,739% dintr-un nucleu. Pitch Correct a folosit 11,690%, peste ținta orientativă de 5%, și a raportat 1023 de eșantioane de latență. Testul de integrare `compensation_aligns_dry_audio_with_a_delayed_track` verifică alinierea unei piste dry cu această latență.
