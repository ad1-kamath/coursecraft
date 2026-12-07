# Font sources

Every file here is unmodified. The google/fonts files were downloaded from
`https://raw.githubusercontent.com/google/fonts/<commit>/<path>`; the Liberation files come from
the official release tarball `liberation-fonts-ttf-2.1.5.tar.gz`
(https://github.com/liberationfonts/liberation-fonts/files/7261482/liberation-fonts-ttf-2.1.5.tar.gz,
release `2.1.5`, tag commit `4b0192046158094654e865245832c66d2104219e`), whose `LICENSE` is kept as `OFL.txt`.

Families that google/fonts now holds only as variable fonts come from the last commit that
still had their static faces (the parent of the commit that removed them). Source Sans 3 has
never had static faces there, so its faces are the static Source Sans Pro 2.045 files (the
same Adobe design under its earlier name), from the parent of the commit that delisted it.
Open Sans has no static OFL faces in google/fonts and is not shipped. Roboto is not shipped
either: the last static faces there (`ofl/roboto/static` at `fa221674a3d7dcdc271c3b9438f3ad23568c6bad`)
are Roboto 2.137, whose own name table says Apache License 2.0, not OFL.

| File | Repository | Commit | Path | SHA-256 |
|---|---|---|---|---|
| `lato/regular.ttf` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/lato/Lato-Regular.ttf` | `d636e4683231f931eda222d588e944d082bfd3bdba02f928bee461c0f185b251` |
| `lato/bold.ttf` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/lato/Lato-Bold.ttf` | `8a0aace75d33794eece4b28187bfc1df0bbd2888b5d8a56e01788c8d65d16be1` |
| `lato/italic.ttf` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/lato/Lato-Italic.ttf` | `e399c44efe1387100531d26c7e4800c5d12251b890d6654a3098c7c679cb1786` |
| `lato/bold-italic.ttf` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/lato/Lato-BoldItalic.ttf` | `62c1b7f0d2e74b45960154c3520efc337b553db0961bfdc950d5618334596cc8` |
| `lato/OFL.txt` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/lato/OFL.txt` | `74ba064d03f1f1c4a952da936c3eb71866c34404916734de3cae73b34357e59e` |
| `poppins/regular.ttf` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/poppins/Poppins-Regular.ttf` | `7e65201e9b79159e2300267cc885e16c8dcef2424cdfa09a29bfb0980a94a7ba` |
| `poppins/bold.ttf` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/poppins/Poppins-Bold.ttf` | `983676516167748b74de6f4771fb384c664fd913acb8b471122ecacf5da5ea6c` |
| `poppins/italic.ttf` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/poppins/Poppins-Italic.ttf` | `4fa76ae75b40f926420514044722cb97f32186cafd3b38263cc34dad7174d46d` |
| `poppins/bold-italic.ttf` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/poppins/Poppins-BoldItalic.ttf` | `3572ac8116a0ac7317d342262b29937bcbaf94d8f03f90df6fe666fa7e2fb43a` |
| `poppins/OFL.txt` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/poppins/OFL.txt` | `6be04893d770899a015649c7aa3b582f871b272f8747a92b78b17c3e5c8b2573` |
| `carlito/regular.ttf` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/carlito/Carlito-Regular.ttf` | `f6418f708baede9789daef5d458c0f53d2a888af9820e8062934e504fedc6595` |
| `carlito/bold.ttf` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/carlito/Carlito-Bold.ttf` | `bb5d20f79b82599ec72983597437373a80f2d2085fa91fc144fd74e876a594db` |
| `carlito/italic.ttf` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/carlito/Carlito-Italic.ttf` | `0b019225e58d702bfedcbd35c21696769f8ee115cb6343f84c2f240312450d1c` |
| `carlito/bold-italic.ttf` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/carlito/Carlito-BoldItalic.ttf` | `b32928186c119599e03ca6a1ffc680fdcb7fac95772f4b95d989cf6cd3861517` |
| `carlito/OFL.txt` | google/fonts | `4662aa00aa3cbe69de11428b65ead922c2ab9683` | `ofl/carlito/OFL.txt` | `58402f82a7c332a700294988fe7554fbb0a63a8d27ccc1ee3bbc640311990a00` |
| `montserrat/regular.ttf` | google/fonts | `160c7fe82ecb74b108d886ed8d27762f6e346163` | `ofl/montserrat/Montserrat-Regular.ttf` | `81ebc3916b524007b756d91d9df13c7673ec401161f2cad161662d08dcf1cc72` |
| `montserrat/bold.ttf` | google/fonts | `160c7fe82ecb74b108d886ed8d27762f6e346163` | `ofl/montserrat/Montserrat-Bold.ttf` | `c4c8cb572a5a2c43d78b3701f4b2349684e6ca4d1557e469af6065b1e099c26c` |
| `montserrat/italic.ttf` | google/fonts | `160c7fe82ecb74b108d886ed8d27762f6e346163` | `ofl/montserrat/Montserrat-Italic.ttf` | `4854167729baeda55f3169812cb10cfadad93614218c2cbe1274fb6123b3a916` |
| `montserrat/bold-italic.ttf` | google/fonts | `160c7fe82ecb74b108d886ed8d27762f6e346163` | `ofl/montserrat/Montserrat-BoldItalic.ttf` | `91371db417bc137a0edb00a9b441c0d4913bbf3320dd038dea124eaf8a565c23` |
| `montserrat/OFL.txt` | google/fonts | `160c7fe82ecb74b108d886ed8d27762f6e346163` | `ofl/montserrat/OFL.txt` | `41f82bb4d24b304f30f7136bc47abdd083782e4265c984160f5649d1e78ea49c` |
| `nunito/regular.ttf` | google/fonts | `c7e2740188205a85323c7385547f6f59b4f2245a` | `ofl/nunito/Nunito-Regular.ttf` | `880ead818af373b0da8c2a3e493f7d0a9c1db149a67a867b04f0952c475d667a` |
| `nunito/bold.ttf` | google/fonts | `c7e2740188205a85323c7385547f6f59b4f2245a` | `ofl/nunito/Nunito-Bold.ttf` | `f922b74ed5cca7c8675d352fd5ed197e0f38b3ac4a427c15b7a3db039dc6294c` |
| `nunito/italic.ttf` | google/fonts | `c7e2740188205a85323c7385547f6f59b4f2245a` | `ofl/nunito/Nunito-Italic.ttf` | `2e19528ebd89ae7bc0442744206730319a03b40d550ac3711c49b691286e7e10` |
| `nunito/bold-italic.ttf` | google/fonts | `c7e2740188205a85323c7385547f6f59b4f2245a` | `ofl/nunito/Nunito-BoldItalic.ttf` | `e34e5bc2560aa0cd5254d7b1c6433f151b6a8dd36fd6f9096527f99fa36496fb` |
| `nunito/OFL.txt` | google/fonts | `c7e2740188205a85323c7385547f6f59b4f2245a` | `ofl/nunito/OFL.txt` | `580df76c95a1ec5ab878ceb25bb3d85c6a076804e9c970c8c6972aea775fdf65` |
| `raleway/regular.ttf` | google/fonts | `10a708073179c32928eb894e53465fca8106772f` | `ofl/raleway/static/Raleway-Regular.ttf` | `cb70f8815eecd850263d54fa59286377b1d7362bec612e981155a00039d8b513` |
| `raleway/bold.ttf` | google/fonts | `10a708073179c32928eb894e53465fca8106772f` | `ofl/raleway/static/Raleway-Bold.ttf` | `6894481ab1c298e9c66f23455ecf05ccb25393d719a6b2d63428358c0409d2d0` |
| `raleway/italic.ttf` | google/fonts | `10a708073179c32928eb894e53465fca8106772f` | `ofl/raleway/static/Raleway-Italic.ttf` | `63f52b6d8e88afa43d94162147ff55846f28af630d834018de5cb7ccc75a8ee8` |
| `raleway/bold-italic.ttf` | google/fonts | `10a708073179c32928eb894e53465fca8106772f` | `ofl/raleway/static/Raleway-BoldItalic.ttf` | `57eb1a701136eca30b52a4847edcec93daa53f0b5597dd98dbc0b07f475ce44a` |
| `raleway/OFL.txt` | google/fonts | `10a708073179c32928eb894e53465fca8106772f` | `ofl/raleway/OFL.txt` | `7e946cf1171784d1015279e7dc35f827957a6b5d1f1f659ae0c98e5f5e37ed9b` |
| `merriweather/regular.ttf` | google/fonts | `e9263a54d43d89ddcf351c5ae8ab2179f1aebc89` | `ofl/merriweather/Merriweather-Regular.ttf` | `bc38fe756b3e259248183fc0b75ad81b02774f3ca68e5e544e925827b0186d40` |
| `merriweather/bold.ttf` | google/fonts | `e9263a54d43d89ddcf351c5ae8ab2179f1aebc89` | `ofl/merriweather/Merriweather-Bold.ttf` | `55139769a87085bff777f68e3ecf92450c21a04c5ddd1e9e9528960ba4088c9f` |
| `merriweather/italic.ttf` | google/fonts | `e9263a54d43d89ddcf351c5ae8ab2179f1aebc89` | `ofl/merriweather/Merriweather-Italic.ttf` | `fc80dbac0ca9da894ae1801df9abe58f6dcca179ec4f8f6f7ea80fd13a1d387d` |
| `merriweather/bold-italic.ttf` | google/fonts | `e9263a54d43d89ddcf351c5ae8ab2179f1aebc89` | `ofl/merriweather/Merriweather-BoldItalic.ttf` | `403b1bece3d70420e65c670315693e9bca255e9c95884d9cb2b334838e67b509` |
| `merriweather/OFL.txt` | google/fonts | `e9263a54d43d89ddcf351c5ae8ab2179f1aebc89` | `ofl/merriweather/OFL.txt` | `a7ba785ad99b6eae0444ab89910e512d4af9865937fddbcb5c72c4f59f55d6ad` |
| `source-sans-3/regular.ttf` | google/fonts | `a7bc06df72f7e1b4e20342e2b04423e579222316` | `ofl/sourcesanspro/SourceSansPro-Regular.ttf` | `3d2e962599d4bd83b797ab813f2017f2c7f7e7e0e2e8e3a497f4e713a0b3c9c9` |
| `source-sans-3/bold.ttf` | google/fonts | `a7bc06df72f7e1b4e20342e2b04423e579222316` | `ofl/sourcesanspro/SourceSansPro-Bold.ttf` | `e1ac971e7b62b2ad0b0bb9f55bc15f6215df8af5bf69e894905341cfdfa51aea` |
| `source-sans-3/italic.ttf` | google/fonts | `a7bc06df72f7e1b4e20342e2b04423e579222316` | `ofl/sourcesanspro/SourceSansPro-Italic.ttf` | `740798947aa0151c6bec4508ba73eb7cb22f9ef2e4354314fc638f66eaa2f072` |
| `source-sans-3/bold-italic.ttf` | google/fonts | `a7bc06df72f7e1b4e20342e2b04423e579222316` | `ofl/sourcesanspro/SourceSansPro-BoldItalic.ttf` | `0ad42cce23ed61aada9e6a156bfa411fd03354067711e04b3bb3c8470f82d8c6` |
| `source-sans-3/OFL.txt` | google/fonts | `a7bc06df72f7e1b4e20342e2b04423e579222316` | `ofl/sourcesanspro/OFL.txt` | `fce9f9e2fb268507a89fceea0b3eccc044f39fc3492968a04fd9e04df5ae95fa` |
| `gelasio/regular.ttf` | google/fonts | `2d8576e38a5b75cd626f89be7a06a03702e94eed` | `ofl/gelasio/Gelasio-Regular.ttf` | `5f99733733e8ee2d96409f28eba7888dc5ff7626eb40f9df7d9b37b15642b544` |
| `gelasio/bold.ttf` | google/fonts | `2d8576e38a5b75cd626f89be7a06a03702e94eed` | `ofl/gelasio/Gelasio-Bold.ttf` | `fc97890f6b059afb5c3ee72ae58707a89281899ecd6e4ad11bf91576ee4c1d95` |
| `gelasio/italic.ttf` | google/fonts | `2d8576e38a5b75cd626f89be7a06a03702e94eed` | `ofl/gelasio/Gelasio-Italic.ttf` | `0df93b4eb365dbe93b4b22edbded45460add10defc97961c57afb350e069a05b` |
| `gelasio/bold-italic.ttf` | google/fonts | `2d8576e38a5b75cd626f89be7a06a03702e94eed` | `ofl/gelasio/Gelasio-BoldItalic.ttf` | `839de43ec55423ed6f592150a1bb7629bc0d6f874652fdd86a0f019a332a60b2` |
| `gelasio/OFL.txt` | google/fonts | `2d8576e38a5b75cd626f89be7a06a03702e94eed` | `ofl/gelasio/OFL.txt` | `af98a2aec12e0ff6aeee941693221ddbfdb86ae4486949e1d54cbedf2422f994` |
| `liberation-sans/regular.ttf` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LiberationSans-Regular.ttf` | `76d04c18ea243f426b7de1f3ad208e927008f961dc5945e5aad352d0dfde8ee8` |
| `liberation-sans/bold.ttf` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LiberationSans-Bold.ttf` | `788abee4c806d660e8aee46689dd8540cd4bb98da03dcc9d171ce3efd99a9173` |
| `liberation-sans/italic.ttf` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LiberationSans-Italic.ttf` | `e5bae5c4cde31f22142753855f4f8fb86da6ff39955ed3c0a11248b0d16948b0` |
| `liberation-sans/bold-italic.ttf` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LiberationSans-BoldItalic.ttf` | `698da70fc191cc5f33ad4d6d3fe830fe4624b898ea2e3169955928b7c491f1ee` |
| `liberation-sans/OFL.txt` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LICENSE` | `93fed46019c38bbe566b479d22148e2e8a1e85ada614accb0211c37b2c61c19b` |
| `liberation-serif/regular.ttf` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LiberationSerif-Regular.ttf` | `058ea80864aef09a23f45cbec2bb5400bc3dfbdea01c3f10538a21fcb497fb74` |
| `liberation-serif/bold.ttf` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LiberationSerif-Bold.ttf` | `d754ba427cfe0bca54ae052384baa8f842da5bd6550ad4da024ac441e7a7d5ce` |
| `liberation-serif/italic.ttf` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LiberationSerif-Italic.ttf` | `0e3dea9f8d613e006ccfa62201f33e265d19167bd0907725c3e145368b04fc2e` |
| `liberation-serif/bold-italic.ttf` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LiberationSerif-BoldItalic.ttf` | `f17db8af71e24d2066b587546021d4f0b296be389512b658dec3c09affeb11a7` |
| `liberation-serif/OFL.txt` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LICENSE` | `93fed46019c38bbe566b479d22148e2e8a1e85ada614accb0211c37b2c61c19b` |
| `liberation-mono/regular.ttf` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LiberationMono-Regular.ttf` | `f2b83c763e8afd21709333370bed4774337fae82267937e2b5aea7e2fbd922c1` |
| `liberation-mono/bold.ttf` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LiberationMono-Bold.ttf` | `bd62a0672d0b9b6710b01df434c80ad54fa5f0835207eb7b17b7a761463067bb` |
| `liberation-mono/italic.ttf` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LiberationMono-Italic.ttf` | `605c01c711b44480a7508d349dfbf3264e81fa43d69e61cfa7d10b86e764c4d1` |
| `liberation-mono/bold-italic.ttf` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LiberationMono-BoldItalic.ttf` | `79451f3c09fe25116098853b7a2ca6e2436220ccc11af022979adbcf195be130` |
| `liberation-mono/OFL.txt` | liberationfonts/liberation-fonts release 2.1.5 | `4b0192046158094654e865245832c66d2104219e` | `liberation-fonts-ttf-2.1.5/LICENSE` | `93fed46019c38bbe566b479d22148e2e8a1e85ada614accb0211c37b2c61c19b` |
