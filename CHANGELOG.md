# Changelog

All notable user-visible changes to `aros-tools` are recorded here. Versions
follow [Semantic Versioning](https://semver.org/), and release entries are
maintained by Release Please from Conventional Commit history.

## [0.6.31](https://github.com/metaneutrons/aros-tools/compare/v0.6.30...v0.6.31) (2027-01-02)


### Features

* **board:** build an SD card image with the complete system for the Pi 4 and Pi 5 ([#703](https://github.com/metaneutrons/aros-tools/issues/703)) ([950f699](https://github.com/metaneutrons/aros-tools/commit/950f69936c4750739bf8c3d889f8a6056bb1f352))
* **board:** build the Raspberry Pi kernel from its own recipes ([#702](https://github.com/metaneutrons/aros-tools/issues/702)) ([787ec33](https://github.com/metaneutrons/aros-tools/commit/787ec334ebc61ae4e1452bdd4e1567f3c2beaa8d))
* **cli:** name the origin of every file and cut packages by it ([#700](https://github.com/metaneutrons/aros-tools/issues/700)) ([8cf292c](https://github.com/metaneutrons/aros-tools/commit/8cf292c4d19839c0e203efee093b660d82138557))


### Bug Fixes

* **ci:** test against an AROS source that can still be checked out ([#705](https://github.com/metaneutrons/aros-tools/issues/705)) ([bd243b2](https://github.com/metaneutrons/aros-tools/commit/bd243b218d299c8f91094c4e909230a6da1dbc98))

## [0.6.30](https://github.com/metaneutrons/aros-tools/compare/v0.6.29...v0.6.30) (2027-01-01)


### Features

* build upstream AROS with the GNU toolchains ([#695](https://github.com/metaneutrons/aros-tools/issues/695)) ([9512ffc](https://github.com/metaneutrons/aros-tools/commit/9512ffc077754aad4383e9de65205bcd8b22543b))
* **build:** limit nested builds with one job budget ([#692](https://github.com/metaneutrons/aros-tools/issues/692)) ([3aff685](https://github.com/metaneutrons/aros-tools/commit/3aff6858dc4a660b9221c1f91674e6334f499d27))
* **cli:** cut an AROS system into packages for nxpk ([#699](https://github.com/metaneutrons/aros-tools/issues/699)) ([0e22fea](https://github.com/metaneutrons/aros-tools/commit/0e22feab77c4d40bce8348affd6d89cac9e4d4d1))
* **transpiler:** read the AOM, LLVM and Mesa recipes of upstream ([#694](https://github.com/metaneutrons/aros-tools/issues/694)) ([9982b71](https://github.com/metaneutrons/aros-tools/commit/9982b71abbc0e7bde7647e4d529f2561ba2728b0))


### Bug Fixes

* boot upstream AROS on the Raspberry Pi and build GRUB on macOS ([#697](https://github.com/metaneutrons/aros-tools/issues/697)) ([2ccfefb](https://github.com/metaneutrons/aros-tools/commit/2ccfefbea52dc7a32ae873576dda9326f41d725a))
* build Mesa and the ESP32-P4 kernel of upstream AROS with GCC ([#696](https://github.com/metaneutrons/aros-tools/issues/696)) ([4efb48f](https://github.com/metaneutrons/aros-tools/commit/4efb48f6cf594cacdd70f6c1dd0d8518850cb72e))
* compile LLVM builds with the code model of upstream AROS ([#698](https://github.com/metaneutrons/aros-tools/issues/698)) ([da647e9](https://github.com/metaneutrons/aros-tools/commit/da647e9c1f7fe7bcdafeac1fcb817cac8de0b24d))
* **transpiler:** accept the ports rule of the upstream charsets recipe ([#691](https://github.com/metaneutrons/aros-tools/issues/691)) ([18abf9b](https://github.com/metaneutrons/aros-tools/commit/18abf9bc18e15c2e1fcb074d798431195e840ad8))

## [0.6.29](https://github.com/metaneutrons/aros-tools/compare/v0.6.28...v0.6.29) (2026-12-30)


### Features

* **release:** add third-party notices to every archive and package ([#685](https://github.com/metaneutrons/aros-tools/issues/685)) ([da24556](https://github.com/metaneutrons/aros-tools/commit/da245560ff1f1a92850301d64946120715994236))
* **toolchain:** add the Rust standard library notices to GNU packages ([#684](https://github.com/metaneutrons/aros-tools/issues/684)) ([130b097](https://github.com/metaneutrons/aros-tools/commit/130b097eb53b436458919e4ebfa499d8b0a64433))


### Bug Fixes

* build the complete PC system and its boot ISO with the public commands ([#681](https://github.com/metaneutrons/aros-tools/issues/681)) ([974f12f](https://github.com/metaneutrons/aros-tools/commit/974f12f36725d33407cda491295ab243d3a48b1d))
* **deps:** update minimatch in the release-please adapter ([#686](https://github.com/metaneutrons/aros-tools/issues/686)) ([e321d22](https://github.com/metaneutrons/aros-tools/commit/e321d22d3ada88f9442e6039b280dc521079d187))
* **fetch:** send no Referer header after a redirect ([#678](https://github.com/metaneutrons/aros-tools/issues/678)) ([8b7df9b](https://github.com/metaneutrons/aros-tools/commit/8b7df9bad7edbda621ae49716b6e239e2232de7e))
* refuse a changed patch on an unpacked archive and run the source tests in CI ([#683](https://github.com/metaneutrons/aros-tools/issues/683)) ([880107c](https://github.com/metaneutrons/aros-tools/commit/880107cb2b3dda4e91db28dc8d45f52c94b79417))
* **release:** wait for a dispatched archive run that is not visible yet ([#682](https://github.com/metaneutrons/aros-tools/issues/682)) ([4b25d5f](https://github.com/metaneutrons/aros-tools/commit/4b25d5fce72d372dac6f2929f73685e2d877955d))

## [0.6.28](https://github.com/metaneutrons/aros-tools/compare/v0.6.27...v0.6.28) (2026-12-28)


### Features

* **toolchain:** build relocatable LLVM packages from upstream AROS ([#665](https://github.com/metaneutrons/aros-tools/issues/665)) ([b5c24e2](https://github.com/metaneutrons/aros-tools/commit/b5c24e2988116d43531115515f1b47c8dcdfd35b))


### Bug Fixes

* **docs:** accept the SDK targets of aros-toolchains 0.3.0 ([#666](https://github.com/metaneutrons/aros-tools/issues/666)) ([2f65d34](https://github.com/metaneutrons/aros-tools/commit/2f65d34d6b9a525948a4e2a9825baa1cb2264cb8))
* **fetch:** accept the way the LLVM recipe shares one source tree ([#669](https://github.com/metaneutrons/aros-tools/issues/669)) ([602de62](https://github.com/metaneutrons/aros-tools/commit/602de62859228cd84b0bc5972f32c7d052509bbf))
* **toolchain:** let both compiler families build the same profile ([#668](https://github.com/metaneutrons/aros-tools/issues/668)) ([b3c8398](https://github.com/metaneutrons/aros-tools/commit/b3c8398f2c43e6edcc9be988e5993abd3aec97d8))
* **toolchain:** pass CMake a plain host C++ compiler for LLVM ([#670](https://github.com/metaneutrons/aros-tools/issues/670)) ([a5ee63b](https://github.com/metaneutrons/aros-tools/commit/a5ee63b642616f3db6a79de7d6ef7066a6cec2ed))

## [0.6.27](https://github.com/metaneutrons/aros-tools/compare/v0.6.26...v0.6.27) (2026-12-26)


### Features

* **transpiler:** build configure packages for the target system ([#662](https://github.com/metaneutrons/aros-tools/issues/662)) ([6a91005](https://github.com/metaneutrons/aros-tools/commit/6a91005915cf77f262f9b2c70e271f7726d874bc))
* **transpiler:** complete Developer on the image ([#664](https://github.com/metaneutrons/aros-tools/issues/664)) ([d986c11](https://github.com/metaneutrons/aros-tools/commit/d986c119f8bf16df54e3d7292d55088b7cab2e67))
* **transpiler:** stage files that hand-written copy rules install ([#659](https://github.com/metaneutrons/aros-tools/issues/659)) ([e698258](https://github.com/metaneutrons/aros-tools/commit/e6982589d32a9fecbb88562c95402ad691e7367e))
* **transpiler:** stage files that hand-written recipes generate ([#660](https://github.com/metaneutrons/aros-tools/issues/660)) ([021fbb0](https://github.com/metaneutrons/aros-tools/commit/021fbb00eb3d57ec26f5c40a833d2d95af43f3f7))
* **transpiler:** stage texts and close the small staging gaps ([#661](https://github.com/metaneutrons/aros-tools/issues/661)) ([3745be2](https://github.com/metaneutrons/aros-tools/commit/3745be27fafe0d541ff070723dace95626d55fdb))


### Bug Fixes

* **engine:** keep package lock files out of the boot ISO ([#663](https://github.com/metaneutrons/aros-tools/issues/663)) ([efd18f7](https://github.com/metaneutrons/aros-tools/commit/efd18f7ca8f4d0780876fa0d69b60033dc9ef715))
* **transpiler:** stage icon presets, wildcard lists and filtered copies ([#657](https://github.com/metaneutrons/aros-tools/issues/657)) ([64f0194](https://github.com/metaneutrons/aros-tools/commit/64f0194e725fe5907bb69601449f2c2826e7bd13))

## [0.6.26](https://github.com/metaneutrons/aros-tools/compare/v0.6.25...v0.6.26) (2026-12-25)


### Features

* **engine:** build the GRUB host lanes on Linux ([#655](https://github.com/metaneutrons/aros-tools/issues/655)) ([80842ba](https://github.com/metaneutrons/aros-tools/commit/80842ba3e972d85308de4f3b665cb87b4fbc6c3b))
* **toolchain:** add license texts and a change notice to GNU packages ([#653](https://github.com/metaneutrons/aros-tools/issues/653)) ([aeeaf03](https://github.com/metaneutrons/aros-tools/commit/aeeaf0398c8e275cbd3afe3c96d356613838b44c))


### Bug Fixes

* **deps:** update vulnerable packages and dependencies ([#646](https://github.com/metaneutrons/aros-tools/issues/646)) ([23aa0f7](https://github.com/metaneutrons/aros-tools/commit/23aa0f7ac9cbae98d66351a5382377145dedaa9c))
* **docs:** read the v0.2.0 toolchain index and update vulnerable packages ([#642](https://github.com/metaneutrons/aros-tools/issues/642)) ([9bc0857](https://github.com/metaneutrons/aros-tools/commit/9bc0857031e4ecbc78cc04c135ecd7efba70d5be))
* **engine:** link the AHI programs with the default library set ([#650](https://github.com/metaneutrons/aros-tools/issues/650)) ([b090c3e](https://github.com/metaneutrons/aros-tools/commit/b090c3e89690d69bcad9cc68d442da7cff3e1870))
* **engine:** resolve the undefined symbols of the AROS next PC build ([#644](https://github.com/metaneutrons/aros-tools/issues/644)) ([e389bab](https://github.com/metaneutrons/aros-tools/commit/e389babd73e8cb8e72ceac00bad498a24182c0f6))
* **engine:** use a version stub in the external CMake host tool test ([#645](https://github.com/metaneutrons/aros-tools/issues/645)) ([ef515ed](https://github.com/metaneutrons/aros-tools/commit/ef515ed213bad53667b0a63be8b9f65bdc68554a))
* **transpiler:** fetch plain files with an empty suffix list ([#654](https://github.com/metaneutrons/aros-tools/issues/654)) ([4f1de10](https://github.com/metaneutrons/aros-tools/commit/4f1de10a8e84f2e73164a0a4516a2eaf1d09aff4))
* **transpiler:** read the Mesa compiler flags from the recipes ([#647](https://github.com/metaneutrons/aros-tools/issues/647)) ([8a30c39](https://github.com/metaneutrons/aros-tools/commit/8a30c39f1aecad87fd58260494bc6f88f0d1f60f))
* **transpiler:** read the nvgfx DRM archive from its recipe ([#641](https://github.com/metaneutrons/aros-tools/issues/641)) ([c28db98](https://github.com/metaneutrons/aros-tools/commit/c28db98c2ed213c585ea2d28f92aae7b40c4c256))


### Known Limitations

* **PC build of AROS `next`:** the build reports success, but about 1,400 files outside `Developer/` are missing from the system image or land in the wrong place, compared with the AROS build system. This affects mainly icons, fonts, help files and datatype descriptors ([#656](https://github.com/metaneutrons/aros-tools/issues/656))
* **`boot-iso`:** this target has not been run with a published toolchain. The image that was tested in QEMU was packed by hand

## [0.6.25](https://github.com/metaneutrons/aros-tools/compare/v0.6.24...v0.6.25) (2026-12-22)


### Features

* **docs:** publish the documentation on Vercel instead of a Cloudflare Worker ([#633](https://github.com/metaneutrons/aros-tools/issues/633)) ([4d99bf4](https://github.com/metaneutrons/aros-tools/commit/4d99bf4f0d38fe2e4f107a21d25111401a5d851d))


### Bug Fixes

* **toolchain:** strip debug information from Linux GNU candidates ([#640](https://github.com/metaneutrons/aros-tools/issues/640)) ([8a91dc8](https://github.com/metaneutrons/aros-tools/commit/8a91dc8f23707d4c3896bdd4fccd72f8cec88d5a))
* **transpiler:** apply genmodule client defaults only to libraries ([#631](https://github.com/metaneutrons/aros-tools/issues/631)) ([84b3a13](https://github.com/metaneutrons/aros-tools/commit/84b3a135726165dddf60823454d07007815be9f5))
* **transpiler:** build objects embedded as byte arrays into a module ([#635](https://github.com/metaneutrons/aros-tools/issues/635)) ([1d2db49](https://github.com/metaneutrons/aros-tools/commit/1d2db49a41e4a19e50a995392429f720dc45c166))

## [0.6.24](https://github.com/metaneutrons/aros-tools/compare/v0.6.23...v0.6.24) (2026-12-20)


### Features

* **build:** select a strict or relaxed build profile ([#626](https://github.com/metaneutrons/aros-tools/issues/626)) ([2dea3d6](https://github.com/metaneutrons/aros-tools/commit/2dea3d60c7b5ed6ac50961bfc0cc09be96746dcc))


### Bug Fixes

* **cmake:** build native host programs and propagate nested compiler contracts ([#617](https://github.com/metaneutrons/aros-tools/issues/617)) ([001ab5e](https://github.com/metaneutrons/aros-tools/commit/001ab5e6133670eee778aa4d054ad56bbda8494b))
* **cmake:** build nested C++ projects as hosted code ([#623](https://github.com/metaneutrons/aros-tools/issues/623)) ([c626297](https://github.com/metaneutrons/aros-tools/commit/c626297c67b23ab1063e133c28f6c7da7d828849))
* **cmake:** keep warnings as errors to AROS-owned sources ([#621](https://github.com/metaneutrons/aros-tools/issues/621)) ([c894788](https://github.com/metaneutrons/aros-tools/commit/c894788448aef6b9ca23c81a7833b633d7798d3a))
* **collect:** audit undefined symbols of direct program and module links ([#629](https://github.com/metaneutrons/aros-tools/issues/629)) ([b7447c0](https://github.com/metaneutrons/aros-tools/commit/b7447c070cdba944f329623a02af0a97de07b3d4))
* **collect:** let an explicit ADD2LIBS version win over PROVIDE ([#627](https://github.com/metaneutrons/aros-tools/issues/627)) ([c548d31](https://github.com/metaneutrons/aros-tools/commit/c548d31e10ad58596da549c86be8ee5b3a3f9f6c))
* **genmodule:** map non-identifier characters in upper-case module names ([#625](https://github.com/metaneutrons/aros-tools/issues/625)) ([63b331f](https://github.com/metaneutrons/aros-tools/commit/63b331f7d065cba6ae71995205e1fdfc70bbfe54))
* **genmodule:** preserve caller-defined interface attribute bases ([#618](https://github.com/metaneutrons/aros-tools/issues/618)) ([237d2b0](https://github.com/metaneutrons/aros-tools/commit/237d2b043b6043c98a02b716089d1558ece1a7dd))
* **mesa:** accept the reviewed AROS patch revisions on next ([#619](https://github.com/metaneutrons/aros-tools/issues/619)) ([4175049](https://github.com/metaneutrons/aros-tools/commit/417504998e7b40de0790ea5b1bc3e8dc494c9b1d))
* **toolchain:** pin GNU host library CPU selection on Linux x86-64 ([#616](https://github.com/metaneutrons/aros-tools/issues/616)) ([20a85a7](https://github.com/metaneutrons/aros-tools/commit/20a85a7729a725037b7be31ac7c35b2af0fd851f))
* **transpiler:** build libssh's AROS glue on the PC lane ([#630](https://github.com/metaneutrons/aros-tools/issues/630)) ([1cf2172](https://github.com/metaneutrons/aros-tools/commit/1cf21728b0220424482605018316230a927be372))
* **transpiler:** build the Mesa 26 AMD lane ([#628](https://github.com/metaneutrons/aros-tools/issues/628)) ([df1e720](https://github.com/metaneutrons/aros-tools/commit/df1e720c94dcee0266781f5ea54c311a7c76f8db))
* **transpiler:** give the Mesa 26 gallium library its auxiliary includes ([#624](https://github.com/metaneutrons/aros-tools/issues/624)) ([ebdd264](https://github.com/metaneutrons/aros-tools/commit/ebdd264336ddf246d59238a4140cfcde7fd89065))

## [0.6.23](https://github.com/metaneutrons/aros-tools/compare/v0.6.22...v0.6.23) (2026-12-17)


### Features

* **transpiler:** resolve native build dependencies and reproduce Guition firmware builds ([#614](https://github.com/metaneutrons/aros-tools/issues/614)) ([834491f](https://github.com/metaneutrons/aros-tools/commit/834491fd818a182a9fd87d251ea21f9348cb9576))


### Bug Fixes

* **collect:** define ARM EHABI index bounds in the final link ([#609](https://github.com/metaneutrons/aros-tools/issues/609)) ([d9226b1](https://github.com/metaneutrons/aros-tools/commit/d9226b1244dbac63d682b6806321f6b1b3c7993b))
* **transpiler:** requalify port, icon and AROSTCP recipes against upstream AROS ([#606](https://github.com/metaneutrons/aros-tools/issues/606)) ([cc0e4e3](https://github.com/metaneutrons/aros-tools/commit/cc0e4e31186621f67cbec208ddf22870ea4744cd))
* **transpiler:** resolve native source inventories, flags and build dependencies ([#615](https://github.com/metaneutrons/aros-tools/issues/615)) ([1c49560](https://github.com/metaneutrons/aros-tools/commit/1c4956066b89875fdc2a0ec2ab672ad6736129c8))

## [0.6.22](https://github.com/metaneutrons/aros-tools/compare/v0.6.21...v0.6.22) (2026-12-12)


### Features

* **toolchain:** admit GNU compilers for x86_64, aarch64 and arm ([#605](https://github.com/metaneutrons/aros-tools/issues/605)) ([7295a61](https://github.com/metaneutrons/aros-tools/commit/7295a61df64456c491722018b61d7deb18703cbe))

## [0.6.21](https://github.com/metaneutrons/aros-tools/compare/v0.6.20...v0.6.21) (2026-12-12)


### Bug Fixes

* **toolchain:** seed neutral GCC checksum options for reproducible cc1 ([#603](https://github.com/metaneutrons/aros-tools/issues/603)) ([651dfcc](https://github.com/metaneutrons/aros-tools/commit/651dfcc3a6e00e32a483e423edf179f1f9119f02))

## [0.6.20](https://github.com/metaneutrons/aros-tools/compare/v0.6.19...v0.6.20) (2026-12-11)


### Bug Fixes

* **collect:** follow upstream collect-aros in library resupply, sets and queries ([#601](https://github.com/metaneutrons/aros-tools/issues/601)) ([b68b1ea](https://github.com/metaneutrons/aros-tools/commit/b68b1ea49360ccced66dfe7cf7c8d911befeec71))

## [0.6.19](https://github.com/metaneutrons/aros-tools/compare/v0.6.18...v0.6.19) (2026-12-11)


### Bug Fixes

* **deps:** update serde to 1.0.230, as 1.0.229 was yanked ([#597](https://github.com/metaneutrons/aros-tools/issues/597)) ([9974ff3](https://github.com/metaneutrons/aros-tools/commit/9974ff368fc93630935188370f2e4aa1c95e9801))
* **toolchain:** stage GNU candidates in a neutral relocatable layout ([#599](https://github.com/metaneutrons/aros-tools/issues/599)) ([db0417c](https://github.com/metaneutrons/aros-tools/commit/db0417c465236907f085045c0f82cd1e169e6029))
* **transpiler:** stage %copy_files_q data files into the system image ([dd4b1b8](https://github.com/metaneutrons/aros-tools/commit/dd4b1b85b786742ace9e134a8c0874b6c14fe21e))

## [0.6.18](https://github.com/metaneutrons/aros-tools/compare/v0.6.17...v0.6.18) (2026-12-08)


### Features

* **toolchain:** accept compiler lanes without SDK generation in release evidence ([#573](https://github.com/metaneutrons/aros-tools/issues/573)) ([d0024d3](https://github.com/metaneutrons/aros-tools/commit/d0024d3f1c179deb4958db5a0d6b87d48cc3cd1e))
* **toolchain:** apply and generate source overlays from upstream PR branches ([#591](https://github.com/metaneutrons/aros-tools/issues/591)) ([ec0f005](https://github.com/metaneutrons/aros-tools/commit/ec0f00588595bf34d112ed47478829eb03468b91))
* **toolchain:** record the compiler run in split qualification evidence ([#574](https://github.com/metaneutrons/aros-tools/issues/574)) ([b743f8f](https://github.com/metaneutrons/aros-tools/commit/b743f8f6187c749b704823c212e784f3363686ae))


### Bug Fixes

* **docs:** update wrangler to 4.171.1 for the ws advisory ([#583](https://github.com/metaneutrons/aros-tools/issues/583)) ([3205ec0](https://github.com/metaneutrons/aros-tools/commit/3205ec0764a31f7e32af91a28328abb248c73f0e))
* **fetch:** apply a patch in the destination when its subdirectory is missing ([#592](https://github.com/metaneutrons/aros-tools/issues/592)) ([a5ce857](https://github.com/metaneutrons/aros-tools/commit/a5ce857e17eceeb58b358f3ee9bf07f76815e2e3))
* **fetch:** keep an intact published source tree that a build extended ([#590](https://github.com/metaneutrons/aros-tools/issues/590)) ([e9fb48b](https://github.com/metaneutrons/aros-tools/commit/e9fb48b9a82ca8e70c2bb6194f6c07151dbf21e2))
* **toolchain:** build upstream's crosstools target ([#593](https://github.com/metaneutrons/aros-tools/issues/593)) ([c9493d1](https://github.com/metaneutrons/aros-tools/commit/c9493d163c937a080f5d76afd094102c847b48a9))
* **toolchain:** give recipe construction the source audit budget ([#589](https://github.com/metaneutrons/aros-tools/issues/589)) ([73d3b7f](https://github.com/metaneutrons/aros-tools/commit/73d3b7f15de260aaa4d7d881900c8d9c068510a3))

## [0.6.17](https://github.com/metaneutrons/aros-tools/compare/v0.6.16...v0.6.17) (2026-11-19)


### Bug Fixes

* **cmake-engine:** archive source archives in deterministic mode ([#560](https://github.com/metaneutrons/aros-tools/issues/560)) ([b9acfa7](https://github.com/metaneutrons/aros-tools/commit/b9acfa76b893d580b1b36fd5a303f7cb4c478743))
* **cmake-engine:** name port source proxies independently of the work directory ([#558](https://github.com/metaneutrons/aros-tools/issues/558)) ([093f1f9](https://github.com/metaneutrons/aros-tools/commit/093f1f9d9d3362dcb6a2e549924af227d9305fb2))
* **deps:** update minimatch for GHSA-g3hv-75wg-m249 ([#563](https://github.com/metaneutrons/aros-tools/issues/563)) ([1e7fdc9](https://github.com/metaneutrons/aros-tools/commit/1e7fdc91b5c0491b0a85458493029bc6a2515f8a))
* **docs:** approve a bounded exception for the unfixable picomatch advisory ([#561](https://github.com/metaneutrons/aros-tools/issues/561)) ([ec8e185](https://github.com/metaneutrons/aros-tools/commit/ec8e185a6a90e4ca1feafa8b520d3971b35aad36))
* **toolchain:** name why the Cargo vendor processes could not start ([#564](https://github.com/metaneutrons/aros-tools/issues/564)) ([ce7865c](https://github.com/metaneutrons/aros-tools/commit/ce7865c1d1df9836e4643e4ebe580a9c85f64e20))

## [0.6.16](https://github.com/metaneutrons/aros-tools/compare/v0.6.15...v0.6.16) (2026-11-14)


### Bug Fixes

* **cmake-engine:** build static archives in deterministic mode ([#551](https://github.com/metaneutrons/aros-tools/issues/551)) ([171b2d8](https://github.com/metaneutrons/aros-tools/commit/171b2d884e5a758c7ae7d777c0f639e879185a5e))
* **cmake-engine:** stage SDK header trees by content, not by timestamp ([#552](https://github.com/metaneutrons/aros-tools/issues/552)) ([a360863](https://github.com/metaneutrons/aros-tools/commit/a3608632d727e5759565d58497dbc6e3dd85571f))
* **deps:** update quinn for RUSTSEC-2026-0523, -0524 and -0538 ([#553](https://github.com/metaneutrons/aros-tools/issues/553)) ([12db3e9](https://github.com/metaneutrons/aros-tools/commit/12db3e9b97ae59d44c2719bd5741b2526d535bf9))
* **genmodule:** honour options noincludes when publishing SDK headers ([#545](https://github.com/metaneutrons/aros-tools/issues/545)) ([b359812](https://github.com/metaneutrons/aros-tools/commit/b3598127ac651e61db1f89bcfdf56e4bd0374148))

## [0.6.15](https://github.com/metaneutrons/aros-tools/compare/v0.6.14...v0.6.15) (2026-11-11)


### Features

* **toolchain:** do not require LLVM SDK generations on macOS ([#543](https://github.com/metaneutrons/aros-tools/issues/543)) ([e1dee28](https://github.com/metaneutrons/aros-tools/commit/e1dee286c11016da79211bc7a857a97af3e2baf6))

## [0.6.14](https://github.com/metaneutrons/aros-tools/compare/v0.6.13...v0.6.14) (2026-11-09)


### Features

* **cli:** expose the dispatcher claim command through the aros runtime ([#541](https://github.com/metaneutrons/aros-tools/issues/541)) ([22ce51b](https://github.com/metaneutrons/aros-tools/commit/22ce51b0bc4e3d90c72c4a41467ba558d6bcf8eb))
* **cli:** expose the protected dispatcher commands through the aros runtime ([#539](https://github.com/metaneutrons/aros-tools/issues/539)) ([58e9956](https://github.com/metaneutrons/aros-tools/commit/58e99568d6c944bdaa078221584b47649cc3ac2c))
* **release:** add dispatcher controller commands for the protected V2 start ([#532](https://github.com/metaneutrons/aros-tools/issues/532)) ([c55c9ec](https://github.com/metaneutrons/aros-tools/commit/c55c9ec259886c32548fc305408354a0e784943d))
* **release:** consume the start with an exclusive marker and add the claim upload ([#540](https://github.com/metaneutrons/aros-tools/issues/540)) ([6859d64](https://github.com/metaneutrons/aros-tools/commit/6859d640dd7203befe4f6ff250e05905dd739d63))
* **release:** re-derive the runtime closure in the dispatcher verify-claim ([#534](https://github.com/metaneutrons/aros-tools/issues/534)) ([94f16bf](https://github.com/metaneutrons/aros-tools/commit/94f16bfab9a28df20aa4b80f0cc514d8bcaa8b80))
* **release:** send the single native dispatch and emit the binding subject ([#535](https://github.com/metaneutrons/aros-tools/issues/535)) ([2a3636f](https://github.com/metaneutrons/aros-tools/commit/2a3636f30c8d7d748137587861e4fe4f45a5d810))

## [0.6.13](https://github.com/metaneutrons/aros-tools/compare/v0.6.12...v0.6.13) (2026-11-08)


### Bug Fixes

* **toolchain:** accept clang's resource-dir spelling in LLVM SDK link traces ([#529](https://github.com/metaneutrons/aros-tools/issues/529)) ([e4be889](https://github.com/metaneutrons/aros-tools/commit/e4be8894ff43badda3e750172034a3b390d764bf))

## [0.6.12](https://github.com/metaneutrons/aros-tools/compare/v0.6.11...v0.6.12) (2026-11-05)


### Features

* **toolchain:** report log location, free space and stderr tail for failed phases ([#524](https://github.com/metaneutrons/aros-tools/issues/524)) ([6846172](https://github.com/metaneutrons/aros-tools/commit/684617258f32334aaf65475498afa782bb7c60c7))


### Bug Fixes

* **genmodule:** do not publish private libdefs shared by several declarations ([#523](https://github.com/metaneutrons/aros-tools/issues/523)) ([4d2ae86](https://github.com/metaneutrons/aros-tools/commit/4d2ae86f1fc4de5f47d4cb5d96c64ed85a6c4480))

## [0.6.11](https://github.com/metaneutrons/aros-tools/compare/v0.6.10...v0.6.11) (2026-10-31)


### Bug Fixes

* **engine:** reseal Mesa 26 GalliumCoreAPI map ([#518](https://github.com/metaneutrons/aros-tools/issues/518)) ([e65a5af](https://github.com/metaneutrons/aros-tools/commit/e65a5afc3d9aff3cda549eeb75acabb617e60282))

## [0.6.10](https://github.com/metaneutrons/aros-tools/compare/v0.6.9...v0.6.10) (2026-10-31)


### Bug Fixes

* **transpiler:** bind Mesa to selected LLVM headers ([#516](https://github.com/metaneutrons/aros-tools/issues/516)) ([cb49a82](https://github.com/metaneutrons/aros-tools/commit/cb49a8298ada51fc031fca55a2aa92aca48cdbde))

## [0.6.9](https://github.com/metaneutrons/aros-tools/compare/v0.6.8...v0.6.9) (2026-10-30)


### Features

* **transpiler:** support LLVM 23 target libraries ([db3b4e9](https://github.com/metaneutrons/aros-tools/commit/db3b4e952efb0ca04d16c64aaa3fec73abcd5101))

## [0.6.8](https://github.com/metaneutrons/aros-tools/compare/v0.6.7...v0.6.8) (2026-10-29)


### Features

* **toolchain:** let one source-lock archive declare several patches ([#510](https://github.com/metaneutrons/aros-tools/issues/510)) ([75ddbd3](https://github.com/metaneutrons/aros-tools/commit/75ddbd3bda1e2681b72cc22ceac89431edd76338))
* **transpiler:** support Mesa 26.2.5 capabilities ([#512](https://github.com/metaneutrons/aros-tools/issues/512)) ([93b54b1](https://github.com/metaneutrons/aros-tools/commit/93b54b1e62faf3245e025824170afae255d2ddec))

## [0.6.7](https://github.com/metaneutrons/aros-tools/compare/v0.6.5...v0.6.7) (2026-10-27)


### Bug Fixes

* **release:** trust the local qualification tap for current Homebrew ([#508](https://github.com/metaneutrons/aros-tools/issues/508)) ([e86a362](https://github.com/metaneutrons/aros-tools/commit/e86a362cd72bacb34d36973723986e1c42f47dfd))
* **transpiler:** accept the AHI configure environment with a pinned SFDC ([#506](https://github.com/metaneutrons/aros-tools/issues/506)) ([190cf75](https://github.com/metaneutrons/aros-tools/commit/190cf7517374eb1e387b6d82a7a6f918bb75115a))

## [0.6.6](https://github.com/metaneutrons/aros-tools/compare/v0.6.5...v0.6.6) (2026-10-27)


### Bug Fixes

* **transpiler:** accept the AHI configure environment with a pinned SFDC ([#506](https://github.com/metaneutrons/aros-tools/issues/506)) ([190cf75](https://github.com/metaneutrons/aros-tools/commit/190cf7517374eb1e387b6d82a7a6f918bb75115a))

## [0.6.5](https://github.com/metaneutrons/aros-tools/compare/v0.6.4...v0.6.5) (2026-10-25)


### Bug Fixes

* **transpiler:** follow the Chromium zlib revision 2b1b62f in the Mesa util capability ([#502](https://github.com/metaneutrons/aros-tools/issues/502)) ([166f448](https://github.com/metaneutrons/aros-tools/commit/166f448fe0c82714c6fbb48633e39a3b7e6721ef))

## [0.6.4](https://github.com/metaneutrons/aros-tools/compare/v0.6.2...v0.6.4) (2026-10-25)


### Bug Fixes

* **release:** keep signing and publication when A/B qualification is skipped ([#500](https://github.com/metaneutrons/aros-tools/issues/500)) ([5b1e6cb](https://github.com/metaneutrons/aros-tools/commit/5b1e6cbd766378eef71a101711039837287d49af))
* **transpiler:** keep the flags before an append to a frozen flag string ([#497](https://github.com/metaneutrons/aros-tools/issues/497)) ([8a2c4f2](https://github.com/metaneutrons/aros-tools/commit/8a2c4f228c26ec55bc459cd2c480bc378d7296c6))
* **transpiler:** leave the Mesa 26 V3D driver out of non-aarch64 profiles ([#498](https://github.com/metaneutrons/aros-tools/issues/498)) ([c79c777](https://github.com/metaneutrons/aros-tools/commit/c79c777cfec4ea5ce35fdb722a446db8635339aa))

## [0.6.3](https://github.com/metaneutrons/aros-tools/compare/v0.6.2...v0.6.3) (2026-10-24)


### Bug Fixes

* **transpiler:** keep the flags before an append to a frozen flag string ([#497](https://github.com/metaneutrons/aros-tools/issues/497)) ([8a2c4f2](https://github.com/metaneutrons/aros-tools/commit/8a2c4f228c26ec55bc459cd2c480bc378d7296c6))
* **transpiler:** leave the Mesa 26 V3D driver out of non-aarch64 profiles ([#498](https://github.com/metaneutrons/aros-tools/issues/498)) ([c79c777](https://github.com/metaneutrons/aros-tools/commit/c79c777cfec4ea5ce35fdb722a446db8635339aa))

## [0.6.2](https://github.com/metaneutrons/aros-tools/compare/v0.6.0...v0.6.2) (2026-10-24)


### Features

* **transpiler:** let several makefiles provide one MetaMake program target ([#493](https://github.com/metaneutrons/aros-tools/issues/493)) ([8041826](https://github.com/metaneutrons/aros-tools/commit/80418266a1d4e0b2e838a910b9cef54a032a789e))


### Bug Fixes

* **release:** admit tagged callers in channel recovery ([037fa70](https://github.com/metaneutrons/aros-tools/commit/037fa706ac79e17bd0bc022da79086f19de8775e))
* **release:** wait resiliently for AUR index convergence ([d11f267](https://github.com/metaneutrons/aros-tools/commit/d11f267b70818feab0aa7fbfaafbad0ffea59941))
* **toolchain:** expose GNU make to Darwin SDK subprocesses ([f701fc0](https://github.com/metaneutrons/aros-tools/commit/f701fc0d428de4752bcca41659f443f6f178639c))
* **transpiler:** admit the reviewed LLVM, gallivm and vc4 recipe revisions ([#495](https://github.com/metaneutrons/aros-tools/issues/495)) ([43bcb2c](https://github.com/metaneutrons/aros-tools/commit/43bcb2c5dd3ea75b5a847dae4359de512dd6a0a7))
* **transpiler:** provide LLVM components for ARM targets ([feb0d84](https://github.com/metaneutrons/aros-tools/commit/feb0d84183ed26d7adf5288b2ec571ab15cccd5f))
* update docs and Rust dependencies for the new advisories ([#494](https://github.com/metaneutrons/aros-tools/issues/494)) ([9ab7ec1](https://github.com/metaneutrons/aros-tools/commit/9ab7ec1357654a804361b255dfe3f7f710a18700))

## [0.6.1](https://github.com/metaneutrons/aros-tools/compare/v0.6.0...v0.6.1) (2026-10-18)


### Bug Fixes

* **release:** admit tagged callers in channel recovery ([037fa70](https://github.com/metaneutrons/aros-tools/commit/037fa706ac79e17bd0bc022da79086f19de8775e))
* **release:** wait resiliently for AUR index convergence ([d11f267](https://github.com/metaneutrons/aros-tools/commit/d11f267b70818feab0aa7fbfaafbad0ffea59941))
* **toolchain:** expose GNU make to Darwin SDK subprocesses ([f701fc0](https://github.com/metaneutrons/aros-tools/commit/f701fc0d428de4752bcca41659f443f6f178639c))
* **transpiler:** provide LLVM components for ARM targets ([feb0d84](https://github.com/metaneutrons/aros-tools/commit/feb0d84183ed26d7adf5288b2ec571ab15cccd5f))

## [0.6.0](https://github.com/metaneutrons/aros-tools/compare/v0.3.19...v0.6.0) (2026-10-18)


### ⚠ BREAKING CHANGES

* **release:** Native Apple Silicon aros-tools binaries now require macOS 15 or newer instead of macOS 13. Existing published archives are unchanged.

### Features

* add reviewed portable board registry contracts ([#326](https://github.com/metaneutrons/aros-tools/issues/326)) ([8a58f21](https://github.com/metaneutrons/aros-tools/commit/8a58f2198872a0c00c44d2e306c5607fa07ec83a))
* **sdk:** add bounded SDK release lock metadata ([#375](https://github.com/metaneutrons/aros-tools/issues/375)) ([677e478](https://github.com/metaneutrons/aros-tools/commit/677e47820be6798e2156e9c29dc9e1985ba716bd))
* **sdk:** add explicit verified acquisition and managed CLI ([466fb0e](https://github.com/metaneutrons/aros-tools/commit/466fb0e01ab6dfd8c2c868207592af59687f7924))
* **sdk:** add source-bound local artifact lifecycle ([#374](https://github.com/metaneutrons/aros-tools/issues/374)) ([910b7f4](https://github.com/metaneutrons/aros-tools/commit/910b7f4f6ce7bd899a82ad93467a749af40fb5c6))
* **sdk:** add verified content-addressed installation and inventory ([#376](https://github.com/metaneutrons/aros-tools/issues/376)) ([6086768](https://github.com/metaneutrons/aros-tools/commit/608676850d22f934b5f7f8636fbabab23153c01d))
* **sdk:** bind product identities to committed source projections ([#414](https://github.com/metaneutrons/aros-tools/issues/414)) ([8121690](https://github.com/metaneutrons/aros-tools/commit/8121690aadbdabde4fe73023640b2dee87ddec25))
* **sdk:** execute sealed target-generic consumer graphs ([#417](https://github.com/metaneutrons/aros-tools/issues/417)) ([2324afb](https://github.com/metaneutrons/aros-tools/commit/2324afb9fe64e83f726bba246a44254ffe3289e0))
* **sdk:** generate native SDKs and stage measured release metadata ([#416](https://github.com/metaneutrons/aros-tools/issues/416)) ([93e9ca0](https://github.com/metaneutrons/aros-tools/commit/93e9ca067acfb766c1633a77b6f88e5edc815cef))
* **sdk:** integrate qualified compiler and SDK runtime ([#457](https://github.com/metaneutrons/aros-tools/issues/457)) ([992d30f](https://github.com/metaneutrons/aros-tools/commit/992d30f49f97d1c44ed5b948550de3b7478977f7))
* **sdk:** restore project SDKs from explicit locks ([c5a660b](https://github.com/metaneutrons/aros-tools/commit/c5a660b8972b8a150f3a34e98f1c83d28f705612))
* **sdk:** select verified SDKs for application projects ([#379](https://github.com/metaneutrons/aros-tools/issues/379)) ([45bf532](https://github.com/metaneutrons/aros-tools/commit/45bf5322c765a0ac36ed6a7dd9cd7ba129ab3df4))
* source-bound native build and AROS-NX/ESP32-P4 native profile admission ([#344](https://github.com/metaneutrons/aros-tools/issues/344)) ([e472bea](https://github.com/metaneutrons/aros-tools/commit/e472bea0d17ec323d9080062ab1da73c841a7785))
* **toolchain:** add bounded RISC-V compiler and artifact contracts ([0b70bf8](https://github.com/metaneutrons/aros-tools/commit/0b70bf8c0332b1966d3c4b6e0f42ce8727ba3f16)), closes [#321](https://github.com/metaneutrons/aros-tools/issues/321)
* **toolchain:** declare native GNU symbol and image utilities ([#331](https://github.com/metaneutrons/aros-tools/issues/331)) ([7387364](https://github.com/metaneutrons/aros-tools/commit/7387364bef28ad4551e823a59b5843c39349dad7))
* **toolchain:** execute source-bound native GNU candidates ([#338](https://github.com/metaneutrons/aros-tools/issues/338)) ([719beb9](https://github.com/metaneutrons/aros-tools/commit/719beb99f55bf7cec75ce8d67a5f96472e9cd32e))
* **toolchain:** expose complete compiler-family release evidence ([6846abc](https://github.com/metaneutrons/aros-tools/commit/6846abcee8e0ca17ba08cc67c01c281fb0e52967))
* **toolchain:** expose native host prerequisite checks ([8fe5dfc](https://github.com/metaneutrons/aros-tools/commit/8fe5dfc9e5689d7165f71c2b55a17abd0e2f04a0))
* **toolchain:** require ordinary native SDK application evidence ([#365](https://github.com/metaneutrons/aros-tools/issues/365)) ([a0f03aa](https://github.com/metaneutrons/aros-tools/commit/a0f03aa407876a86b15ddefc964357051adbe483))
* **toolchain:** resolve GNU executable roles from verified payloads ([f47f176](https://github.com/metaneutrons/aros-tools/commit/f47f176475cf78a550f5df7dedb30c185d80e783))
* **toolchain:** restore compiler-family integration and native SDK boundaries ([#363](https://github.com/metaneutrons/aros-tools/issues/363)) ([985b03c](https://github.com/metaneutrons/aros-tools/commit/985b03c4fa46933800ec4b17fbde56f1d04680c0))


### Bug Fixes

* **archives:** bound payload metadata and preserve safe Unicode paths ([#373](https://github.com/metaneutrons/aros-tools/issues/373)) ([19612ec](https://github.com/metaneutrons/aros-tools/commit/19612ec86774d9efce24547871adc62ede364cf7))
* **ci:** bound docs audit and serialize executable fixtures ([#332](https://github.com/metaneutrons/aros-tools/issues/332)) ([6cf4d58](https://github.com/metaneutrons/aros-tools/commit/6cf4d587d3d9dbe8f40eefa9c9661c49c09d835d))
* **ci:** qualify GNU compiler fixtures against verified packages ([1e45c84](https://github.com/metaneutrons/aros-tools/commit/1e45c84d41f259d5cf14ace6e2e01b77c6771138))
* **cmake:** generate SDK comments from source-relative config paths ([42dabc7](https://github.com/metaneutrons/aros-tools/commit/42dabc7b263ae84fb58bf8c96e6d58fb27ea7bf9))
* **collect:** allow library-free links before SDK installation ([#366](https://github.com/metaneutrons/aros-tools/issues/366)) ([d32821f](https://github.com/metaneutrons/aros-tools/commit/d32821f04739dab1361189a7d78b6fb6cea6e043))
* **collect:** preserve GNU driver default output semantics ([#334](https://github.com/metaneutrons/aros-tools/issues/334)) ([dbb106b](https://github.com/metaneutrons/aros-tools/commit/dbb106b1f6b701718f8a7cc6ac446354b1c9351a))
* **deps:** update rustls for current security advisories ([#469](https://github.com/metaneutrons/aros-tools/issues/469)) ([6900cd4](https://github.com/metaneutrons/aros-tools/commit/6900cd4972e011f0fd76af7cdb5d35ac638d4c88))
* **docs:** override miniflare's sharp with the patched release ([#346](https://github.com/metaneutrons/aros-tools/issues/346)) ([7b2d17b](https://github.com/metaneutrons/aros-tools/commit/7b2d17b8d3c424eccfd3a2aa93d9c9d8249bf232))
* **docs:** render complete CLI contract tables ([674d293](https://github.com/metaneutrons/aros-tools/commit/674d293119e5f81b5979c90a20eeee755301ba5f))
* **docs:** update documentation tooling past the high advisories ([#340](https://github.com/metaneutrons/aros-tools/issues/340)) ([84d9e78](https://github.com/metaneutrons/aros-tools/commit/84d9e78a3a786fd22e17bf08dec58885f3195132))
* **engine:** hash the Mesa 26 GalliumCoreAPI consumer's ABI flags ([#356](https://github.com/metaneutrons/aros-tools/issues/356)) ([d15feec](https://github.com/metaneutrons/aros-tools/commit/d15feecd90a8bb768168f780cf2c0970540e8189))
* **fetch:** try the next declared source when one serves the wrong bytes ([#357](https://github.com/metaneutrons/aros-tools/issues/357)) ([6633aae](https://github.com/metaneutrons/aros-tools/commit/6633aaef90cf41f44e99e3678286159cee8f254e))
* **grub:** select a validated installed Python fallback ([7517f90](https://github.com/metaneutrons/aros-tools/commit/7517f907e130215e8e45f193c489f8a2e82b07fe))
* let pc-x86_64, rpi-aarch64 and arm-raspi configure again after [#344](https://github.com/metaneutrons/aros-tools/issues/344) ([#354](https://github.com/metaneutrons/aros-tools/issues/354)) ([91ac5cb](https://github.com/metaneutrons/aros-tools/commit/91ac5cb4096d658e54b58c98278f11899af00f33))
* **native:** build the ESP32-P4 profiles with the local compiler ([#351](https://github.com/metaneutrons/aros-tools/issues/351)) ([8ab9c8d](https://github.com/metaneutrons/aros-tools/commit/8ab9c8db04d2115458daf4ccdbe5cadb962f1fab))
* **process:** observe pipe EOF before the cleanup deadline ([#335](https://github.com/metaneutrons/aros-tools/issues/335)) ([f4800d4](https://github.com/metaneutrons/aros-tools/commit/f4800d40d0736869ee9da2bc466e380908610891))
* **release:** align native Rust containers with the pinned toolchain ([#476](https://github.com/metaneutrons/aros-tools/issues/476)) ([2fd9fd7](https://github.com/metaneutrons/aros-tools/commit/2fd9fd7898cc1e2a529048482bd576d144efba7b))
* **release:** authenticate tag governance with the job token ([#466](https://github.com/metaneutrons/aros-tools/issues/466)) ([cdecfbe](https://github.com/metaneutrons/aros-tools/commit/cdecfbef8aae6b1fdf05142e32a1ad0e9f4a6501))
* **release:** automate qualified promotion and close native SDK build gaps ([#358](https://github.com/metaneutrons/aros-tools/issues/358)) ([5e2d1da](https://github.com/metaneutrons/aros-tools/commit/5e2d1da228e56fd9fe156de5f8b469287fd554ea))
* **release:** bind draft normalization to admitted identity ([7580ed7](https://github.com/metaneutrons/aros-tools/commit/7580ed70fe70e842ccd23eb57ebdb9795639e36a))
* **release:** prepare versions from published history ([#464](https://github.com/metaneutrons/aros-tools/issues/464)) ([42a2cea](https://github.com/metaneutrons/aros-tools/commit/42a2cea14d2599be66a53bc446c352e2ff4a5f1e))
* **release:** preserve the merged PR API contract ([#462](https://github.com/metaneutrons/aros-tools/issues/462)) ([9a3f74e](https://github.com/metaneutrons/aros-tools/commit/9a3f74e4d6d0958ca817c53806e6c5da5de15b7c))
* **release:** require macOS 15 for native tools ([90d10c4](https://github.com/metaneutrons/aros-tools/commit/90d10c4240070decd3c05be12e60bb5f64c0bdc6))
* **release:** respect Release Please label transition ([8225097](https://github.com/metaneutrons/aros-tools/commit/82250976177e14c4be74ba02b6eec69313480ce6))
* **sdk:** bind native generation to an explicit source epoch ([2eebd15](https://github.com/metaneutrons/aros-tools/commit/2eebd1581312054af23e160d6e386e94210262be))
* tolerate release PR API head convergence ([#271](https://github.com/metaneutrons/aros-tools/issues/271)) ([8b4a7e1](https://github.com/metaneutrons/aros-tools/commit/8b4a7e1cf4b50148694857517afd2beff4912297))
* **toolchain:** accept source-supported C++ collector forms ([d22fd0d](https://github.com/metaneutrons/aros-tools/commit/d22fd0d9d13603a3200dd90f4986d9e2e0a8029c))
* **toolchain:** admit locked YAML for LLVM host builds ([07562db](https://github.com/metaneutrons/aros-tools/commit/07562dbbb59523fccfa61308f0054d0b75cfb074))
* **toolchain:** close offline compatibility archive validation ([b838866](https://github.com/metaneutrons/aros-tools/commit/b8388668878db17c3c9dc0b22082a56d6a75ed4a))
* **toolchain:** isolate Cargo and correct SDK input traces ([64f325c](https://github.com/metaneutrons/aros-tools/commit/64f325c117ae5183c0953eb3e3f082bd5405cc11))
* **toolchain:** reject producer Rust pins below the tools MSRV ([d88d921](https://github.com/metaneutrons/aros-tools/commit/d88d9216b4c5bf3cb95c86d182e3e57654f7b70f))
* **toolchain:** seal offline MetaMake source consumption ([#336](https://github.com/metaneutrons/aros-tools/issues/336)) ([42596fb](https://github.com/metaneutrons/aros-tools/commit/42596fb9645894aa5bf391bb7fa0bb98419e1bba))
* **transpiler:** carry the defines of an architecture include declaration to its consumers ([#352](https://github.com/metaneutrons/aros-tools/issues/352)) ([eb76fe6](https://github.com/metaneutrons/aros-tools/commit/eb76fe6929d2f56777d89d057a14966d29b1046e)), closes [#350](https://github.com/metaneutrons/aros-tools/issues/350)
* **transpiler:** compose source-verified architecture object lanes ([#458](https://github.com/metaneutrons/aros-tools/issues/458)) ([38b2b4c](https://github.com/metaneutrons/aros-tools/commit/38b2b4cb38a0796b907b0f6fb956a35d396329f2))
* **transpiler:** reduce a module reached only through its headers to a headers-only module ([#349](https://github.com/metaneutrons/aros-tools/issues/349)) ([21fffe9](https://github.com/metaneutrons/aros-tools/commit/21fffe9fd4d972dcd7cc9641ecdaa7c70d57fa77))
* **transpiler:** resolve $(AROS_TOOLCHAIN) in MetaMake target names ([#355](https://github.com/metaneutrons/aros-tools/issues/355)) ([3362cd7](https://github.com/metaneutrons/aros-tools/commit/3362cd79773f35085cc1c03a6b0339622da0c61a))

## [0.5.0](https://github.com/metaneutrons/aros-tools/compare/v0.3.19...v0.5.0) (2026-10-18)


### ⚠ BREAKING CHANGES

* **release:** Native Apple Silicon aros-tools binaries now require macOS 15 or newer instead of macOS 13. Existing published archives are unchanged.

### Features

* add reviewed portable board registry contracts ([#326](https://github.com/metaneutrons/aros-tools/issues/326)) ([8a58f21](https://github.com/metaneutrons/aros-tools/commit/8a58f2198872a0c00c44d2e306c5607fa07ec83a))
* **sdk:** add bounded SDK release lock metadata ([#375](https://github.com/metaneutrons/aros-tools/issues/375)) ([677e478](https://github.com/metaneutrons/aros-tools/commit/677e47820be6798e2156e9c29dc9e1985ba716bd))
* **sdk:** add explicit verified acquisition and managed CLI ([466fb0e](https://github.com/metaneutrons/aros-tools/commit/466fb0e01ab6dfd8c2c868207592af59687f7924))
* **sdk:** add source-bound local artifact lifecycle ([#374](https://github.com/metaneutrons/aros-tools/issues/374)) ([910b7f4](https://github.com/metaneutrons/aros-tools/commit/910b7f4f6ce7bd899a82ad93467a749af40fb5c6))
* **sdk:** add verified content-addressed installation and inventory ([#376](https://github.com/metaneutrons/aros-tools/issues/376)) ([6086768](https://github.com/metaneutrons/aros-tools/commit/608676850d22f934b5f7f8636fbabab23153c01d))
* **sdk:** bind product identities to committed source projections ([#414](https://github.com/metaneutrons/aros-tools/issues/414)) ([8121690](https://github.com/metaneutrons/aros-tools/commit/8121690aadbdabde4fe73023640b2dee87ddec25))
* **sdk:** execute sealed target-generic consumer graphs ([#417](https://github.com/metaneutrons/aros-tools/issues/417)) ([2324afb](https://github.com/metaneutrons/aros-tools/commit/2324afb9fe64e83f726bba246a44254ffe3289e0))
* **sdk:** generate native SDKs and stage measured release metadata ([#416](https://github.com/metaneutrons/aros-tools/issues/416)) ([93e9ca0](https://github.com/metaneutrons/aros-tools/commit/93e9ca067acfb766c1633a77b6f88e5edc815cef))
* **sdk:** integrate qualified compiler and SDK runtime ([#457](https://github.com/metaneutrons/aros-tools/issues/457)) ([992d30f](https://github.com/metaneutrons/aros-tools/commit/992d30f49f97d1c44ed5b948550de3b7478977f7))
* **sdk:** restore project SDKs from explicit locks ([c5a660b](https://github.com/metaneutrons/aros-tools/commit/c5a660b8972b8a150f3a34e98f1c83d28f705612))
* **sdk:** select verified SDKs for application projects ([#379](https://github.com/metaneutrons/aros-tools/issues/379)) ([45bf532](https://github.com/metaneutrons/aros-tools/commit/45bf5322c765a0ac36ed6a7dd9cd7ba129ab3df4))
* source-bound native build and AROS-NX/ESP32-P4 native profile admission ([#344](https://github.com/metaneutrons/aros-tools/issues/344)) ([e472bea](https://github.com/metaneutrons/aros-tools/commit/e472bea0d17ec323d9080062ab1da73c841a7785))
* **toolchain:** add bounded RISC-V compiler and artifact contracts ([0b70bf8](https://github.com/metaneutrons/aros-tools/commit/0b70bf8c0332b1966d3c4b6e0f42ce8727ba3f16)), closes [#321](https://github.com/metaneutrons/aros-tools/issues/321)
* **toolchain:** declare native GNU symbol and image utilities ([#331](https://github.com/metaneutrons/aros-tools/issues/331)) ([7387364](https://github.com/metaneutrons/aros-tools/commit/7387364bef28ad4551e823a59b5843c39349dad7))
* **toolchain:** execute source-bound native GNU candidates ([#338](https://github.com/metaneutrons/aros-tools/issues/338)) ([719beb9](https://github.com/metaneutrons/aros-tools/commit/719beb99f55bf7cec75ce8d67a5f96472e9cd32e))
* **toolchain:** expose complete compiler-family release evidence ([6846abc](https://github.com/metaneutrons/aros-tools/commit/6846abcee8e0ca17ba08cc67c01c281fb0e52967))
* **toolchain:** expose native host prerequisite checks ([8fe5dfc](https://github.com/metaneutrons/aros-tools/commit/8fe5dfc9e5689d7165f71c2b55a17abd0e2f04a0))
* **toolchain:** require ordinary native SDK application evidence ([#365](https://github.com/metaneutrons/aros-tools/issues/365)) ([a0f03aa](https://github.com/metaneutrons/aros-tools/commit/a0f03aa407876a86b15ddefc964357051adbe483))
* **toolchain:** resolve GNU executable roles from verified payloads ([f47f176](https://github.com/metaneutrons/aros-tools/commit/f47f176475cf78a550f5df7dedb30c185d80e783))
* **toolchain:** restore compiler-family integration and native SDK boundaries ([#363](https://github.com/metaneutrons/aros-tools/issues/363)) ([985b03c](https://github.com/metaneutrons/aros-tools/commit/985b03c4fa46933800ec4b17fbde56f1d04680c0))


### Bug Fixes

* **archives:** bound payload metadata and preserve safe Unicode paths ([#373](https://github.com/metaneutrons/aros-tools/issues/373)) ([19612ec](https://github.com/metaneutrons/aros-tools/commit/19612ec86774d9efce24547871adc62ede364cf7))
* **ci:** bound docs audit and serialize executable fixtures ([#332](https://github.com/metaneutrons/aros-tools/issues/332)) ([6cf4d58](https://github.com/metaneutrons/aros-tools/commit/6cf4d587d3d9dbe8f40eefa9c9661c49c09d835d))
* **ci:** qualify GNU compiler fixtures against verified packages ([1e45c84](https://github.com/metaneutrons/aros-tools/commit/1e45c84d41f259d5cf14ace6e2e01b77c6771138))
* **cmake:** generate SDK comments from source-relative config paths ([42dabc7](https://github.com/metaneutrons/aros-tools/commit/42dabc7b263ae84fb58bf8c96e6d58fb27ea7bf9))
* **collect:** allow library-free links before SDK installation ([#366](https://github.com/metaneutrons/aros-tools/issues/366)) ([d32821f](https://github.com/metaneutrons/aros-tools/commit/d32821f04739dab1361189a7d78b6fb6cea6e043))
* **collect:** preserve GNU driver default output semantics ([#334](https://github.com/metaneutrons/aros-tools/issues/334)) ([dbb106b](https://github.com/metaneutrons/aros-tools/commit/dbb106b1f6b701718f8a7cc6ac446354b1c9351a))
* **deps:** update rustls for current security advisories ([#469](https://github.com/metaneutrons/aros-tools/issues/469)) ([6900cd4](https://github.com/metaneutrons/aros-tools/commit/6900cd4972e011f0fd76af7cdb5d35ac638d4c88))
* **docs:** override miniflare's sharp with the patched release ([#346](https://github.com/metaneutrons/aros-tools/issues/346)) ([7b2d17b](https://github.com/metaneutrons/aros-tools/commit/7b2d17b8d3c424eccfd3a2aa93d9c9d8249bf232))
* **docs:** render complete CLI contract tables ([674d293](https://github.com/metaneutrons/aros-tools/commit/674d293119e5f81b5979c90a20eeee755301ba5f))
* **docs:** update documentation tooling past the high advisories ([#340](https://github.com/metaneutrons/aros-tools/issues/340)) ([84d9e78](https://github.com/metaneutrons/aros-tools/commit/84d9e78a3a786fd22e17bf08dec58885f3195132))
* **engine:** hash the Mesa 26 GalliumCoreAPI consumer's ABI flags ([#356](https://github.com/metaneutrons/aros-tools/issues/356)) ([d15feec](https://github.com/metaneutrons/aros-tools/commit/d15feecd90a8bb768168f780cf2c0970540e8189))
* **fetch:** try the next declared source when one serves the wrong bytes ([#357](https://github.com/metaneutrons/aros-tools/issues/357)) ([6633aae](https://github.com/metaneutrons/aros-tools/commit/6633aaef90cf41f44e99e3678286159cee8f254e))
* **grub:** select a validated installed Python fallback ([7517f90](https://github.com/metaneutrons/aros-tools/commit/7517f907e130215e8e45f193c489f8a2e82b07fe))
* let pc-x86_64, rpi-aarch64 and arm-raspi configure again after [#344](https://github.com/metaneutrons/aros-tools/issues/344) ([#354](https://github.com/metaneutrons/aros-tools/issues/354)) ([91ac5cb](https://github.com/metaneutrons/aros-tools/commit/91ac5cb4096d658e54b58c98278f11899af00f33))
* **native:** build the ESP32-P4 profiles with the local compiler ([#351](https://github.com/metaneutrons/aros-tools/issues/351)) ([8ab9c8d](https://github.com/metaneutrons/aros-tools/commit/8ab9c8db04d2115458daf4ccdbe5cadb962f1fab))
* **process:** observe pipe EOF before the cleanup deadline ([#335](https://github.com/metaneutrons/aros-tools/issues/335)) ([f4800d4](https://github.com/metaneutrons/aros-tools/commit/f4800d40d0736869ee9da2bc466e380908610891))
* **release:** align native Rust containers with the pinned toolchain ([#476](https://github.com/metaneutrons/aros-tools/issues/476)) ([2fd9fd7](https://github.com/metaneutrons/aros-tools/commit/2fd9fd7898cc1e2a529048482bd576d144efba7b))
* **release:** authenticate tag governance with the job token ([#466](https://github.com/metaneutrons/aros-tools/issues/466)) ([cdecfbe](https://github.com/metaneutrons/aros-tools/commit/cdecfbef8aae6b1fdf05142e32a1ad0e9f4a6501))
* **release:** automate qualified promotion and close native SDK build gaps ([#358](https://github.com/metaneutrons/aros-tools/issues/358)) ([5e2d1da](https://github.com/metaneutrons/aros-tools/commit/5e2d1da228e56fd9fe156de5f8b469287fd554ea))
* **release:** prepare versions from published history ([#464](https://github.com/metaneutrons/aros-tools/issues/464)) ([42a2cea](https://github.com/metaneutrons/aros-tools/commit/42a2cea14d2599be66a53bc446c352e2ff4a5f1e))
* **release:** preserve the merged PR API contract ([#462](https://github.com/metaneutrons/aros-tools/issues/462)) ([9a3f74e](https://github.com/metaneutrons/aros-tools/commit/9a3f74e4d6d0958ca817c53806e6c5da5de15b7c))
* **release:** require macOS 15 for native tools ([90d10c4](https://github.com/metaneutrons/aros-tools/commit/90d10c4240070decd3c05be12e60bb5f64c0bdc6))
* **release:** respect Release Please label transition ([8225097](https://github.com/metaneutrons/aros-tools/commit/82250976177e14c4be74ba02b6eec69313480ce6))
* **sdk:** bind native generation to an explicit source epoch ([2eebd15](https://github.com/metaneutrons/aros-tools/commit/2eebd1581312054af23e160d6e386e94210262be))
* tolerate release PR API head convergence ([#271](https://github.com/metaneutrons/aros-tools/issues/271)) ([8b4a7e1](https://github.com/metaneutrons/aros-tools/commit/8b4a7e1cf4b50148694857517afd2beff4912297))
* **toolchain:** accept source-supported C++ collector forms ([d22fd0d](https://github.com/metaneutrons/aros-tools/commit/d22fd0d9d13603a3200dd90f4986d9e2e0a8029c))
* **toolchain:** admit locked YAML for LLVM host builds ([07562db](https://github.com/metaneutrons/aros-tools/commit/07562dbbb59523fccfa61308f0054d0b75cfb074))
* **toolchain:** close offline compatibility archive validation ([b838866](https://github.com/metaneutrons/aros-tools/commit/b8388668878db17c3c9dc0b22082a56d6a75ed4a))
* **toolchain:** isolate Cargo and correct SDK input traces ([64f325c](https://github.com/metaneutrons/aros-tools/commit/64f325c117ae5183c0953eb3e3f082bd5405cc11))
* **toolchain:** reject producer Rust pins below the tools MSRV ([d88d921](https://github.com/metaneutrons/aros-tools/commit/d88d9216b4c5bf3cb95c86d182e3e57654f7b70f))
* **toolchain:** seal offline MetaMake source consumption ([#336](https://github.com/metaneutrons/aros-tools/issues/336)) ([42596fb](https://github.com/metaneutrons/aros-tools/commit/42596fb9645894aa5bf391bb7fa0bb98419e1bba))
* **transpiler:** carry the defines of an architecture include declaration to its consumers ([#352](https://github.com/metaneutrons/aros-tools/issues/352)) ([eb76fe6](https://github.com/metaneutrons/aros-tools/commit/eb76fe6929d2f56777d89d057a14966d29b1046e)), closes [#350](https://github.com/metaneutrons/aros-tools/issues/350)
* **transpiler:** compose source-verified architecture object lanes ([#458](https://github.com/metaneutrons/aros-tools/issues/458)) ([38b2b4c](https://github.com/metaneutrons/aros-tools/commit/38b2b4cb38a0796b907b0f6fb956a35d396329f2))
* **transpiler:** reduce a module reached only through its headers to a headers-only module ([#349](https://github.com/metaneutrons/aros-tools/issues/349)) ([21fffe9](https://github.com/metaneutrons/aros-tools/commit/21fffe9fd4d972dcd7cc9641ecdaa7c70d57fa77))
* **transpiler:** resolve $(AROS_TOOLCHAIN) in MetaMake target names ([#355](https://github.com/metaneutrons/aros-tools/issues/355)) ([3362cd7](https://github.com/metaneutrons/aros-tools/commit/3362cd79773f35085cc1c03a6b0339622da0c61a))

## [0.4.0](https://github.com/metaneutrons/aros-tools/compare/v0.3.19...v0.4.0) (2026-10-17)


### ⚠ BREAKING CHANGES

* **release:** Native Apple Silicon aros-tools binaries now require macOS 15 or newer instead of macOS 13. Existing published archives are unchanged.

### Features

* add reviewed portable board registry contracts ([#326](https://github.com/metaneutrons/aros-tools/issues/326)) ([8a58f21](https://github.com/metaneutrons/aros-tools/commit/8a58f2198872a0c00c44d2e306c5607fa07ec83a))
* **sdk:** add bounded SDK release lock metadata ([#375](https://github.com/metaneutrons/aros-tools/issues/375)) ([677e478](https://github.com/metaneutrons/aros-tools/commit/677e47820be6798e2156e9c29dc9e1985ba716bd))
* **sdk:** add explicit verified acquisition and managed CLI ([466fb0e](https://github.com/metaneutrons/aros-tools/commit/466fb0e01ab6dfd8c2c868207592af59687f7924))
* **sdk:** add source-bound local artifact lifecycle ([#374](https://github.com/metaneutrons/aros-tools/issues/374)) ([910b7f4](https://github.com/metaneutrons/aros-tools/commit/910b7f4f6ce7bd899a82ad93467a749af40fb5c6))
* **sdk:** add verified content-addressed installation and inventory ([#376](https://github.com/metaneutrons/aros-tools/issues/376)) ([6086768](https://github.com/metaneutrons/aros-tools/commit/608676850d22f934b5f7f8636fbabab23153c01d))
* **sdk:** bind product identities to committed source projections ([#414](https://github.com/metaneutrons/aros-tools/issues/414)) ([8121690](https://github.com/metaneutrons/aros-tools/commit/8121690aadbdabde4fe73023640b2dee87ddec25))
* **sdk:** execute sealed target-generic consumer graphs ([#417](https://github.com/metaneutrons/aros-tools/issues/417)) ([2324afb](https://github.com/metaneutrons/aros-tools/commit/2324afb9fe64e83f726bba246a44254ffe3289e0))
* **sdk:** generate native SDKs and stage measured release metadata ([#416](https://github.com/metaneutrons/aros-tools/issues/416)) ([93e9ca0](https://github.com/metaneutrons/aros-tools/commit/93e9ca067acfb766c1633a77b6f88e5edc815cef))
* **sdk:** integrate qualified compiler and SDK runtime ([#457](https://github.com/metaneutrons/aros-tools/issues/457)) ([992d30f](https://github.com/metaneutrons/aros-tools/commit/992d30f49f97d1c44ed5b948550de3b7478977f7))
* **sdk:** restore project SDKs from explicit locks ([c5a660b](https://github.com/metaneutrons/aros-tools/commit/c5a660b8972b8a150f3a34e98f1c83d28f705612))
* **sdk:** select verified SDKs for application projects ([#379](https://github.com/metaneutrons/aros-tools/issues/379)) ([45bf532](https://github.com/metaneutrons/aros-tools/commit/45bf5322c765a0ac36ed6a7dd9cd7ba129ab3df4))
* source-bound native build and AROS-NX/ESP32-P4 native profile admission ([#344](https://github.com/metaneutrons/aros-tools/issues/344)) ([e472bea](https://github.com/metaneutrons/aros-tools/commit/e472bea0d17ec323d9080062ab1da73c841a7785))
* **toolchain:** add bounded RISC-V compiler and artifact contracts ([0b70bf8](https://github.com/metaneutrons/aros-tools/commit/0b70bf8c0332b1966d3c4b6e0f42ce8727ba3f16)), closes [#321](https://github.com/metaneutrons/aros-tools/issues/321)
* **toolchain:** declare native GNU symbol and image utilities ([#331](https://github.com/metaneutrons/aros-tools/issues/331)) ([7387364](https://github.com/metaneutrons/aros-tools/commit/7387364bef28ad4551e823a59b5843c39349dad7))
* **toolchain:** execute source-bound native GNU candidates ([#338](https://github.com/metaneutrons/aros-tools/issues/338)) ([719beb9](https://github.com/metaneutrons/aros-tools/commit/719beb99f55bf7cec75ce8d67a5f96472e9cd32e))
* **toolchain:** expose complete compiler-family release evidence ([6846abc](https://github.com/metaneutrons/aros-tools/commit/6846abcee8e0ca17ba08cc67c01c281fb0e52967))
* **toolchain:** expose native host prerequisite checks ([8fe5dfc](https://github.com/metaneutrons/aros-tools/commit/8fe5dfc9e5689d7165f71c2b55a17abd0e2f04a0))
* **toolchain:** require ordinary native SDK application evidence ([#365](https://github.com/metaneutrons/aros-tools/issues/365)) ([a0f03aa](https://github.com/metaneutrons/aros-tools/commit/a0f03aa407876a86b15ddefc964357051adbe483))
* **toolchain:** resolve GNU executable roles from verified payloads ([f47f176](https://github.com/metaneutrons/aros-tools/commit/f47f176475cf78a550f5df7dedb30c185d80e783))
* **toolchain:** restore compiler-family integration and native SDK boundaries ([#363](https://github.com/metaneutrons/aros-tools/issues/363)) ([985b03c](https://github.com/metaneutrons/aros-tools/commit/985b03c4fa46933800ec4b17fbde56f1d04680c0))


### Bug Fixes

* **archives:** bound payload metadata and preserve safe Unicode paths ([#373](https://github.com/metaneutrons/aros-tools/issues/373)) ([19612ec](https://github.com/metaneutrons/aros-tools/commit/19612ec86774d9efce24547871adc62ede364cf7))
* **ci:** bound docs audit and serialize executable fixtures ([#332](https://github.com/metaneutrons/aros-tools/issues/332)) ([6cf4d58](https://github.com/metaneutrons/aros-tools/commit/6cf4d587d3d9dbe8f40eefa9c9661c49c09d835d))
* **ci:** qualify GNU compiler fixtures against verified packages ([1e45c84](https://github.com/metaneutrons/aros-tools/commit/1e45c84d41f259d5cf14ace6e2e01b77c6771138))
* **cmake:** generate SDK comments from source-relative config paths ([42dabc7](https://github.com/metaneutrons/aros-tools/commit/42dabc7b263ae84fb58bf8c96e6d58fb27ea7bf9))
* **collect:** allow library-free links before SDK installation ([#366](https://github.com/metaneutrons/aros-tools/issues/366)) ([d32821f](https://github.com/metaneutrons/aros-tools/commit/d32821f04739dab1361189a7d78b6fb6cea6e043))
* **collect:** preserve GNU driver default output semantics ([#334](https://github.com/metaneutrons/aros-tools/issues/334)) ([dbb106b](https://github.com/metaneutrons/aros-tools/commit/dbb106b1f6b701718f8a7cc6ac446354b1c9351a))
* **deps:** update rustls for current security advisories ([#469](https://github.com/metaneutrons/aros-tools/issues/469)) ([6900cd4](https://github.com/metaneutrons/aros-tools/commit/6900cd4972e011f0fd76af7cdb5d35ac638d4c88))
* **docs:** override miniflare's sharp with the patched release ([#346](https://github.com/metaneutrons/aros-tools/issues/346)) ([7b2d17b](https://github.com/metaneutrons/aros-tools/commit/7b2d17b8d3c424eccfd3a2aa93d9c9d8249bf232))
* **docs:** render complete CLI contract tables ([674d293](https://github.com/metaneutrons/aros-tools/commit/674d293119e5f81b5979c90a20eeee755301ba5f))
* **docs:** update documentation tooling past the high advisories ([#340](https://github.com/metaneutrons/aros-tools/issues/340)) ([84d9e78](https://github.com/metaneutrons/aros-tools/commit/84d9e78a3a786fd22e17bf08dec58885f3195132))
* **engine:** hash the Mesa 26 GalliumCoreAPI consumer's ABI flags ([#356](https://github.com/metaneutrons/aros-tools/issues/356)) ([d15feec](https://github.com/metaneutrons/aros-tools/commit/d15feecd90a8bb768168f780cf2c0970540e8189))
* **fetch:** try the next declared source when one serves the wrong bytes ([#357](https://github.com/metaneutrons/aros-tools/issues/357)) ([6633aae](https://github.com/metaneutrons/aros-tools/commit/6633aaef90cf41f44e99e3678286159cee8f254e))
* **grub:** select a validated installed Python fallback ([7517f90](https://github.com/metaneutrons/aros-tools/commit/7517f907e130215e8e45f193c489f8a2e82b07fe))
* let pc-x86_64, rpi-aarch64 and arm-raspi configure again after [#344](https://github.com/metaneutrons/aros-tools/issues/344) ([#354](https://github.com/metaneutrons/aros-tools/issues/354)) ([91ac5cb](https://github.com/metaneutrons/aros-tools/commit/91ac5cb4096d658e54b58c98278f11899af00f33))
* **native:** build the ESP32-P4 profiles with the local compiler ([#351](https://github.com/metaneutrons/aros-tools/issues/351)) ([8ab9c8d](https://github.com/metaneutrons/aros-tools/commit/8ab9c8db04d2115458daf4ccdbe5cadb962f1fab))
* **process:** observe pipe EOF before the cleanup deadline ([#335](https://github.com/metaneutrons/aros-tools/issues/335)) ([f4800d4](https://github.com/metaneutrons/aros-tools/commit/f4800d40d0736869ee9da2bc466e380908610891))
* **release:** align native Rust containers with the pinned toolchain ([#476](https://github.com/metaneutrons/aros-tools/issues/476)) ([2fd9fd7](https://github.com/metaneutrons/aros-tools/commit/2fd9fd7898cc1e2a529048482bd576d144efba7b))
* **release:** authenticate tag governance with the job token ([#466](https://github.com/metaneutrons/aros-tools/issues/466)) ([cdecfbe](https://github.com/metaneutrons/aros-tools/commit/cdecfbef8aae6b1fdf05142e32a1ad0e9f4a6501))
* **release:** automate qualified promotion and close native SDK build gaps ([#358](https://github.com/metaneutrons/aros-tools/issues/358)) ([5e2d1da](https://github.com/metaneutrons/aros-tools/commit/5e2d1da228e56fd9fe156de5f8b469287fd554ea))
* **release:** prepare versions from published history ([#464](https://github.com/metaneutrons/aros-tools/issues/464)) ([42a2cea](https://github.com/metaneutrons/aros-tools/commit/42a2cea14d2599be66a53bc446c352e2ff4a5f1e))
* **release:** preserve the merged PR API contract ([#462](https://github.com/metaneutrons/aros-tools/issues/462)) ([9a3f74e](https://github.com/metaneutrons/aros-tools/commit/9a3f74e4d6d0958ca817c53806e6c5da5de15b7c))
* **release:** require macOS 15 for native tools ([90d10c4](https://github.com/metaneutrons/aros-tools/commit/90d10c4240070decd3c05be12e60bb5f64c0bdc6))
* **sdk:** bind native generation to an explicit source epoch ([2eebd15](https://github.com/metaneutrons/aros-tools/commit/2eebd1581312054af23e160d6e386e94210262be))
* tolerate release PR API head convergence ([#271](https://github.com/metaneutrons/aros-tools/issues/271)) ([8b4a7e1](https://github.com/metaneutrons/aros-tools/commit/8b4a7e1cf4b50148694857517afd2beff4912297))
* **toolchain:** accept source-supported C++ collector forms ([d22fd0d](https://github.com/metaneutrons/aros-tools/commit/d22fd0d9d13603a3200dd90f4986d9e2e0a8029c))
* **toolchain:** admit locked YAML for LLVM host builds ([07562db](https://github.com/metaneutrons/aros-tools/commit/07562dbbb59523fccfa61308f0054d0b75cfb074))
* **toolchain:** close offline compatibility archive validation ([b838866](https://github.com/metaneutrons/aros-tools/commit/b8388668878db17c3c9dc0b22082a56d6a75ed4a))
* **toolchain:** isolate Cargo and correct SDK input traces ([64f325c](https://github.com/metaneutrons/aros-tools/commit/64f325c117ae5183c0953eb3e3f082bd5405cc11))
* **toolchain:** reject producer Rust pins below the tools MSRV ([d88d921](https://github.com/metaneutrons/aros-tools/commit/d88d9216b4c5bf3cb95c86d182e3e57654f7b70f))
* **toolchain:** seal offline MetaMake source consumption ([#336](https://github.com/metaneutrons/aros-tools/issues/336)) ([42596fb](https://github.com/metaneutrons/aros-tools/commit/42596fb9645894aa5bf391bb7fa0bb98419e1bba))
* **transpiler:** carry the defines of an architecture include declaration to its consumers ([#352](https://github.com/metaneutrons/aros-tools/issues/352)) ([eb76fe6](https://github.com/metaneutrons/aros-tools/commit/eb76fe6929d2f56777d89d057a14966d29b1046e)), closes [#350](https://github.com/metaneutrons/aros-tools/issues/350)
* **transpiler:** compose source-verified architecture object lanes ([#458](https://github.com/metaneutrons/aros-tools/issues/458)) ([38b2b4c](https://github.com/metaneutrons/aros-tools/commit/38b2b4cb38a0796b907b0f6fb956a35d396329f2))
* **transpiler:** reduce a module reached only through its headers to a headers-only module ([#349](https://github.com/metaneutrons/aros-tools/issues/349)) ([21fffe9](https://github.com/metaneutrons/aros-tools/commit/21fffe9fd4d972dcd7cc9641ecdaa7c70d57fa77))
* **transpiler:** resolve $(AROS_TOOLCHAIN) in MetaMake target names ([#355](https://github.com/metaneutrons/aros-tools/issues/355)) ([3362cd7](https://github.com/metaneutrons/aros-tools/commit/3362cd79773f35085cc1c03a6b0339622da0c61a))

## [0.3.20](https://github.com/metaneutrons/aros-tools/compare/v0.3.19...v0.3.20) (2026-10-13)


### Features

* add reviewed portable board registry contracts ([#326](https://github.com/metaneutrons/aros-tools/issues/326)) ([8a58f21](https://github.com/metaneutrons/aros-tools/commit/8a58f2198872a0c00c44d2e306c5607fa07ec83a))
* **sdk:** add bounded SDK release lock metadata ([#375](https://github.com/metaneutrons/aros-tools/issues/375)) ([677e478](https://github.com/metaneutrons/aros-tools/commit/677e47820be6798e2156e9c29dc9e1985ba716bd))
* **sdk:** add explicit verified acquisition and managed CLI ([466fb0e](https://github.com/metaneutrons/aros-tools/commit/466fb0e01ab6dfd8c2c868207592af59687f7924))
* **sdk:** add source-bound local artifact lifecycle ([#374](https://github.com/metaneutrons/aros-tools/issues/374)) ([910b7f4](https://github.com/metaneutrons/aros-tools/commit/910b7f4f6ce7bd899a82ad93467a749af40fb5c6))
* **sdk:** add verified content-addressed installation and inventory ([#376](https://github.com/metaneutrons/aros-tools/issues/376)) ([6086768](https://github.com/metaneutrons/aros-tools/commit/608676850d22f934b5f7f8636fbabab23153c01d))
* **sdk:** bind product identities to committed source projections ([#414](https://github.com/metaneutrons/aros-tools/issues/414)) ([8121690](https://github.com/metaneutrons/aros-tools/commit/8121690aadbdabde4fe73023640b2dee87ddec25))
* **sdk:** execute sealed target-generic consumer graphs ([#417](https://github.com/metaneutrons/aros-tools/issues/417)) ([2324afb](https://github.com/metaneutrons/aros-tools/commit/2324afb9fe64e83f726bba246a44254ffe3289e0))
* **sdk:** generate native SDKs and stage measured release metadata ([#416](https://github.com/metaneutrons/aros-tools/issues/416)) ([93e9ca0](https://github.com/metaneutrons/aros-tools/commit/93e9ca067acfb766c1633a77b6f88e5edc815cef))
* **sdk:** integrate qualified compiler and SDK runtime ([#457](https://github.com/metaneutrons/aros-tools/issues/457)) ([992d30f](https://github.com/metaneutrons/aros-tools/commit/992d30f49f97d1c44ed5b948550de3b7478977f7))
* **sdk:** restore project SDKs from explicit locks ([c5a660b](https://github.com/metaneutrons/aros-tools/commit/c5a660b8972b8a150f3a34e98f1c83d28f705612))
* **sdk:** select verified SDKs for application projects ([#379](https://github.com/metaneutrons/aros-tools/issues/379)) ([45bf532](https://github.com/metaneutrons/aros-tools/commit/45bf5322c765a0ac36ed6a7dd9cd7ba129ab3df4))
* source-bound native build and AROS-NX/ESP32-P4 native profile admission ([#344](https://github.com/metaneutrons/aros-tools/issues/344)) ([e472bea](https://github.com/metaneutrons/aros-tools/commit/e472bea0d17ec323d9080062ab1da73c841a7785))
* **toolchain:** add bounded RISC-V compiler and artifact contracts ([0b70bf8](https://github.com/metaneutrons/aros-tools/commit/0b70bf8c0332b1966d3c4b6e0f42ce8727ba3f16)), closes [#321](https://github.com/metaneutrons/aros-tools/issues/321)
* **toolchain:** declare native GNU symbol and image utilities ([#331](https://github.com/metaneutrons/aros-tools/issues/331)) ([7387364](https://github.com/metaneutrons/aros-tools/commit/7387364bef28ad4551e823a59b5843c39349dad7))
* **toolchain:** execute source-bound native GNU candidates ([#338](https://github.com/metaneutrons/aros-tools/issues/338)) ([719beb9](https://github.com/metaneutrons/aros-tools/commit/719beb99f55bf7cec75ce8d67a5f96472e9cd32e))
* **toolchain:** expose complete compiler-family release evidence ([6846abc](https://github.com/metaneutrons/aros-tools/commit/6846abcee8e0ca17ba08cc67c01c281fb0e52967))
* **toolchain:** require ordinary native SDK application evidence ([#365](https://github.com/metaneutrons/aros-tools/issues/365)) ([a0f03aa](https://github.com/metaneutrons/aros-tools/commit/a0f03aa407876a86b15ddefc964357051adbe483))
* **toolchain:** resolve GNU executable roles from verified payloads ([f47f176](https://github.com/metaneutrons/aros-tools/commit/f47f176475cf78a550f5df7dedb30c185d80e783))
* **toolchain:** restore compiler-family integration and native SDK boundaries ([#363](https://github.com/metaneutrons/aros-tools/issues/363)) ([985b03c](https://github.com/metaneutrons/aros-tools/commit/985b03c4fa46933800ec4b17fbde56f1d04680c0))


### Bug Fixes

* **archives:** bound payload metadata and preserve safe Unicode paths ([#373](https://github.com/metaneutrons/aros-tools/issues/373)) ([19612ec](https://github.com/metaneutrons/aros-tools/commit/19612ec86774d9efce24547871adc62ede364cf7))
* **ci:** bound docs audit and serialize executable fixtures ([#332](https://github.com/metaneutrons/aros-tools/issues/332)) ([6cf4d58](https://github.com/metaneutrons/aros-tools/commit/6cf4d587d3d9dbe8f40eefa9c9661c49c09d835d))
* **ci:** qualify GNU compiler fixtures against verified packages ([1e45c84](https://github.com/metaneutrons/aros-tools/commit/1e45c84d41f259d5cf14ace6e2e01b77c6771138))
* **cmake:** generate SDK comments from source-relative config paths ([42dabc7](https://github.com/metaneutrons/aros-tools/commit/42dabc7b263ae84fb58bf8c96e6d58fb27ea7bf9))
* **collect:** allow library-free links before SDK installation ([#366](https://github.com/metaneutrons/aros-tools/issues/366)) ([d32821f](https://github.com/metaneutrons/aros-tools/commit/d32821f04739dab1361189a7d78b6fb6cea6e043))
* **collect:** preserve GNU driver default output semantics ([#334](https://github.com/metaneutrons/aros-tools/issues/334)) ([dbb106b](https://github.com/metaneutrons/aros-tools/commit/dbb106b1f6b701718f8a7cc6ac446354b1c9351a))
* **docs:** override miniflare's sharp with the patched release ([#346](https://github.com/metaneutrons/aros-tools/issues/346)) ([7b2d17b](https://github.com/metaneutrons/aros-tools/commit/7b2d17b8d3c424eccfd3a2aa93d9c9d8249bf232))
* **docs:** render complete CLI contract tables ([674d293](https://github.com/metaneutrons/aros-tools/commit/674d293119e5f81b5979c90a20eeee755301ba5f))
* **docs:** update documentation tooling past the high advisories ([#340](https://github.com/metaneutrons/aros-tools/issues/340)) ([84d9e78](https://github.com/metaneutrons/aros-tools/commit/84d9e78a3a786fd22e17bf08dec58885f3195132))
* **engine:** hash the Mesa 26 GalliumCoreAPI consumer's ABI flags ([#356](https://github.com/metaneutrons/aros-tools/issues/356)) ([d15feec](https://github.com/metaneutrons/aros-tools/commit/d15feecd90a8bb768168f780cf2c0970540e8189))
* **fetch:** try the next declared source when one serves the wrong bytes ([#357](https://github.com/metaneutrons/aros-tools/issues/357)) ([6633aae](https://github.com/metaneutrons/aros-tools/commit/6633aaef90cf41f44e99e3678286159cee8f254e))
* let pc-x86_64, rpi-aarch64 and arm-raspi configure again after [#344](https://github.com/metaneutrons/aros-tools/issues/344) ([#354](https://github.com/metaneutrons/aros-tools/issues/354)) ([91ac5cb](https://github.com/metaneutrons/aros-tools/commit/91ac5cb4096d658e54b58c98278f11899af00f33))
* **native:** build the ESP32-P4 profiles with the local compiler ([#351](https://github.com/metaneutrons/aros-tools/issues/351)) ([8ab9c8d](https://github.com/metaneutrons/aros-tools/commit/8ab9c8db04d2115458daf4ccdbe5cadb962f1fab))
* **process:** observe pipe EOF before the cleanup deadline ([#335](https://github.com/metaneutrons/aros-tools/issues/335)) ([f4800d4](https://github.com/metaneutrons/aros-tools/commit/f4800d40d0736869ee9da2bc466e380908610891))
* **release:** automate qualified promotion and close native SDK build gaps ([#358](https://github.com/metaneutrons/aros-tools/issues/358)) ([5e2d1da](https://github.com/metaneutrons/aros-tools/commit/5e2d1da228e56fd9fe156de5f8b469287fd554ea))
* **sdk:** bind native generation to an explicit source epoch ([2eebd15](https://github.com/metaneutrons/aros-tools/commit/2eebd1581312054af23e160d6e386e94210262be))
* tolerate release PR API head convergence ([#271](https://github.com/metaneutrons/aros-tools/issues/271)) ([8b4a7e1](https://github.com/metaneutrons/aros-tools/commit/8b4a7e1cf4b50148694857517afd2beff4912297))
* **toolchain:** accept source-supported C++ collector forms ([d22fd0d](https://github.com/metaneutrons/aros-tools/commit/d22fd0d9d13603a3200dd90f4986d9e2e0a8029c))
* **toolchain:** close offline compatibility archive validation ([b838866](https://github.com/metaneutrons/aros-tools/commit/b8388668878db17c3c9dc0b22082a56d6a75ed4a))
* **toolchain:** reject producer Rust pins below the tools MSRV ([d88d921](https://github.com/metaneutrons/aros-tools/commit/d88d9216b4c5bf3cb95c86d182e3e57654f7b70f))
* **toolchain:** seal offline MetaMake source consumption ([#336](https://github.com/metaneutrons/aros-tools/issues/336)) ([42596fb](https://github.com/metaneutrons/aros-tools/commit/42596fb9645894aa5bf391bb7fa0bb98419e1bba))
* **transpiler:** carry the defines of an architecture include declaration to its consumers ([#352](https://github.com/metaneutrons/aros-tools/issues/352)) ([eb76fe6](https://github.com/metaneutrons/aros-tools/commit/eb76fe6929d2f56777d89d057a14966d29b1046e)), closes [#350](https://github.com/metaneutrons/aros-tools/issues/350)
* **transpiler:** compose source-verified architecture object lanes ([#458](https://github.com/metaneutrons/aros-tools/issues/458)) ([38b2b4c](https://github.com/metaneutrons/aros-tools/commit/38b2b4cb38a0796b907b0f6fb956a35d396329f2))
* **transpiler:** reduce a module reached only through its headers to a headers-only module ([#349](https://github.com/metaneutrons/aros-tools/issues/349)) ([21fffe9](https://github.com/metaneutrons/aros-tools/commit/21fffe9fd4d972dcd7cc9641ecdaa7c70d57fa77))
* **transpiler:** resolve $(AROS_TOOLCHAIN) in MetaMake target names ([#355](https://github.com/metaneutrons/aros-tools/issues/355)) ([3362cd7](https://github.com/metaneutrons/aros-tools/commit/3362cd79773f35085cc1c03a6b0339622da0c61a))

## [0.3.19](https://github.com/metaneutrons/aros-tools/compare/v0.3.18...v0.3.19) (2026-10-02)


### Bug Fixes

* **ahi:** prevent ETXTBSY races in installation tests ([#316](https://github.com/metaneutrons/aros-tools/issues/316)) ([b418027](https://github.com/metaneutrons/aros-tools/commit/b418027c7b935008d0e3a7132c559f1615791b06))
* **release:** grant finalizer pull request read access ([#312](https://github.com/metaneutrons/aros-tools/issues/312)) ([05dcbe4](https://github.com/metaneutrons/aros-tools/commit/05dcbe4993e0949c716c140dfcab2f63b6629ceb))
* **transpiler:** order declared cross-file Python consumers ([#315](https://github.com/metaneutrons/aros-tools/issues/315)) ([ca4592a](https://github.com/metaneutrons/aros-tools/commit/ca4592a87fb752d43cc71db6408d4abb56b33971))

## [0.3.18](https://github.com/metaneutrons/aros-tools/compare/v0.3.17...v0.3.18) (2026-10-02)


### Bug Fixes

* **cmake:** resolve runtime module outputs after root selection ([#310](https://github.com/metaneutrons/aros-tools/issues/310)) ([54b9673](https://github.com/metaneutrons/aros-tools/commit/54b96738856c0ec31881950d2e6b184204a842c0))

## [0.3.17](https://github.com/metaneutrons/aros-tools/compare/v0.3.16...v0.3.17) (2026-10-01)


### Features

* **media:** qualify native PC BIOS ISO build ([#297](https://github.com/metaneutrons/aros-tools/issues/297)) ([31350a0](https://github.com/metaneutrons/aros-tools/commit/31350a0cd913283092573ad972bf059072737a6f))


### Bug Fixes

* **cmake:** select external archive flags from the active link rule ([#308](https://github.com/metaneutrons/aros-tools/issues/308)) ([7825c47](https://github.com/metaneutrons/aros-tools/commit/7825c47eb56c67f9509fc0e98def60e33fdc5f9c))
* **docs:** update devalue past affected security versions ([#305](https://github.com/metaneutrons/aros-tools/issues/305)) ([6e2de7a](https://github.com/metaneutrons/aros-tools/commit/6e2de7ab7172011875b8d8f9c863f9afa3a04f1e))
* **transpiler:** preserve architecture quote include semantics ([#307](https://github.com/metaneutrons/aros-tools/issues/307)) ([4f66415](https://github.com/metaneutrons/aros-tools/commit/4f6641512cfd27d675e3ca8cbde228e4583706e2))

## [0.3.16](https://github.com/metaneutrons/aros-tools/compare/v0.3.15...v0.3.16) (2026-09-29)


### Bug Fixes

* **release:** remove verified orphaned OpenSSL runner symlink ([205ff04](https://github.com/metaneutrons/aros-tools/commit/205ff043bc741b9ce6d376c4cf82f7d13b5fe342))

## [0.3.15](https://github.com/metaneutrons/aros-tools/compare/v0.3.14...v0.3.15) (2026-09-29)


### Bug Fixes

* **release:** unlink legacy OpenSSL on macOS qualification runners ([d22e3ef](https://github.com/metaneutrons/aros-tools/commit/d22e3ef6566f22e166d35c4ad8fa6c728cd4c017))

## [0.3.14](https://github.com/metaneutrons/aros-tools/compare/v0.3.13...v0.3.14) (2026-09-29)


### Features

* add closed media input receipt contracts ([0913b2e](https://github.com/metaneutrons/aros-tools/commit/0913b2e628d9609d2a3452c2f45ffebcc2782749))
* add read-only media artifact inspection ([4dca3ef](https://github.com/metaneutrons/aros-tools/commit/4dca3ef6f41d585d84f0d26012f16653c15bcb92))
* add verified media image build command ([2fd2542](https://github.com/metaneutrons/aros-tools/commit/2fd25424169f620a3b82a0df1991e7eb7c8db248))
* bind media profiles to external input locks ([940fe45](https://github.com/metaneutrons/aros-tools/commit/940fe45387c2f9d1d2812ac1d649a7cf158f6a6e))
* bind media receipts to source and toolchain identities ([f110ebe](https://github.com/metaneutrons/aros-tools/commit/f110ebe7bd9e6a4bf65f2d1cce7df9799192610e))
* build BIOS-bootable PC ISO from audited GRUB assets ([c8407e9](https://github.com/metaneutrons/aros-tools/commit/c8407e97e526ef09f65cd4a5d6ea684b105d70a0))
* compose and verify complete PC ISO media plans ([#293](https://github.com/metaneutrons/aros-tools/issues/293)) ([f0c2c33](https://github.com/metaneutrons/aros-tools/commit/f0c2c33406dd85ca61953316105d66d7e20f4a14))
* declare closed format-specific media layouts ([#286](https://github.com/metaneutrons/aros-tools/issues/286)) ([862ac2b](https://github.com/metaneutrons/aros-tools/commit/862ac2b68e2e04b2ccbbba0bde404b1948443a16))
* emit measured CMake media build receipts ([#285](https://github.com/metaneutrons/aros-tools/issues/285)) ([0a0ff20](https://github.com/metaneutrons/aros-tools/commit/0a0ff2063dad0d664212ccff0dd6db38bd207df7))
* **media:** compose verified deterministic FAT32 artifacts ([4617b3b](https://github.com/metaneutrons/aros-tools/commit/4617b3b36bdf05051ac78e8e2ee2cbc2b8138132))
* **media:** resolve verified image composition plans ([c30ce02](https://github.com/metaneutrons/aros-tools/commit/c30ce025a42570f17aade038c2c357ef192f1ac6))
* **media:** verify composed FAT32 artifacts independently ([fe3b0f2](https://github.com/metaneutrons/aros-tools/commit/fe3b0f249b40ee7ec7da3fdcb87f8bc68dcdd001))
* move board media layouts into reviewed profiles ([b75f293](https://github.com/metaneutrons/aros-tools/commit/b75f2936c2bdd69930fbb90eb85b4dcb00b75b31))
* validate locked external media inputs ([c96abf3](https://github.com/metaneutrons/aros-tools/commit/c96abf36dfd1eac12b58b5bff8a480b58ae1b522))


### Bug Fixes

* accept GitHub App REST actor in release finalization ([62e2ec4](https://github.com/metaneutrons/aros-tools/commit/62e2ec408f7a1b80b55f82361699ad48cfe0693d))
* accept real PC target names in media contracts ([5851bba](https://github.com/metaneutrons/aros-tools/commit/5851bba8cecf1c4d93a3a88451051321092e9835))
* admit reviewed upstream Mesa 26 V3D device-tree recipe ([d47e0aa](https://github.com/metaneutrons/aros-tools/commit/d47e0aaf29dc6c599d8cb8b9c4972f9c03346c39))
* keep PC bootstrap Multiboot header within first 8 KiB ([d20a0a3](https://github.com/metaneutrons/aros-tools/commit/d20a0a370a3a23982e12544ac20d84b14809ed3a))
* pin patched Undici in documentation tooling ([b0efc37](https://github.com/metaneutrons/aros-tools/commit/b0efc3780651202491cce1cb4358ff148f491619))

## [0.3.13](https://github.com/metaneutrons/aros-tools/compare/v0.3.12...v0.3.13) (2026-09-27)


### Features

* **grub:** qualify closed GRUB 2.16 host and ISO lanes ([#249](https://github.com/metaneutrons/aros-tools/issues/249)) ([6fc86e1](https://github.com/metaneutrons/aros-tools/commit/6fc86e195c5ba53f0d9d6ad3e46b94940f0878c6))
* **mesa:** close GalliumCoreAPI ARM product graph ([#255](https://github.com/metaneutrons/aros-tools/issues/255)) ([8dc6eb4](https://github.com/metaneutrons/aros-tools/commit/8dc6eb4a23060d70aa1c3066f4a555965fb88156))
* **mesa:** model Mesa 26 source and generator capability ([#253](https://github.com/metaneutrons/aros-tools/issues/253)) ([87963ad](https://github.com/metaneutrons/aros-tools/commit/87963adcdd33ed33a6877151fadabced6a1c69fa))
* **transpiler:** carry explicit upstream target selectors ([ce5e02f](https://github.com/metaneutrons/aros-tools/commit/ce5e02f4cf5ce9c1a921adb20be969ae376dbb27))
* **transpiler:** order dependent Python generator outputs ([#252](https://github.com/metaneutrons/aros-tools/issues/252)) ([0aa2eac](https://github.com/metaneutrons/aros-tools/commit/0aa2eacc4f1b44e71897f0994afe4bb9e0712205))


### Bug Fixes

* accept historical stable releases in final verification ([#232](https://github.com/metaneutrons/aros-tools/issues/232)) ([25524ad](https://github.com/metaneutrons/aros-tools/commit/25524ad193ef50caa1eeccb06ef56c5ac340a437))
* close Mesa 26 EGL module source graph ([df8f7ea](https://github.com/metaneutrons/aros-tools/commit/df8f7ea0d9bbdf3a062eb49a6de0df27a8bd13cb))
* close Mesa 26 format generator and Gallium inputs ([#258](https://github.com/metaneutrons/aros-tools/issues/258)) ([4a5b61e](https://github.com/metaneutrons/aros-tools/commit/4a5b61e84d24d81ed06ca987ff4ab29a1893f1b8))
* establish policy baseline for Mesa 26 script entry points ([d5d8efa](https://github.com/metaneutrons/aros-tools/commit/d5d8efa17ebe642eb62016c8f44fbbff8cea006e))
* pass explicit Mesa selector from target profiles ([02b10d4](https://github.com/metaneutrons/aros-tools/commit/02b10d415c520a2c3bf84bcf0e4023b77d9e0aeb))
* qualify Mesa 26 source and producer contracts ([#260](https://github.com/metaneutrons/aros-tools/issues/260)) ([c204695](https://github.com/metaneutrons/aros-tools/commit/c204695815e176b016b82cb0bafbfe436b76d84b))
* restore automatic Release Please history discovery ([fc135b4](https://github.com/metaneutrons/aros-tools/commit/fc135b4ac1b6691f9243adcdcb70ecb1bbc380b4))
* **transpiler:** accept exact upstream wireless flags ([5ef1417](https://github.com/metaneutrons/aros-tools/commit/5ef14173deaf88f3a55db6c6ec0e25236068668a))
* **transpiler:** resolve explicit selectors in fetch recipes ([#251](https://github.com/metaneutrons/aros-tools/issues/251)) ([d28c136](https://github.com/metaneutrons/aros-tools/commit/d28c136b3a39e448f56c9232ca5f39c5f7de1dee))

## [0.3.12](https://github.com/metaneutrons/aros-tools/compare/v0.3.9...v0.3.12) (2026-09-26)

Versions 0.3.10 and 0.3.11 were not published; their changes are included in 0.3.12.

### Bug Fixes

* restore reusable release workflow token ceiling ([#230](https://github.com/metaneutrons/aros-tools/issues/230)) ([06a85af](https://github.com/metaneutrons/aros-tools/commit/06a85af995ee323640b49fe6bf6477215500993f))

## [0.3.11](https://github.com/metaneutrons/aros-tools/compare/v0.3.9...v0.3.11) (2026-09-26; not published)

### Bug Fixes

* bound Release Please after untagged 0.3.10 ([#228](https://github.com/metaneutrons/aros-tools/issues/228)) ([a1caea1](https://github.com/metaneutrons/aros-tools/commit/a1caea1e4614010096c9fdf28c03502781d4936e))
* test derived build profiles after preset removal ([#226](https://github.com/metaneutrons/aros-tools/issues/226)) ([3d628be](https://github.com/metaneutrons/aros-tools/commit/3d628bedabb90af1810d12cce0405263a8926dcc))

## [0.3.10](https://github.com/metaneutrons/aros-tools/compare/v0.3.9...7a75f4e32f07162648f24b4df4bf466828a3b376) (2026-09-26; not published)


### Bug Fixes

* **release:** align Homebrew publication with release targets ([d634fa7](https://github.com/metaneutrons/aros-tools/commit/d634fa7d594552160dcb7c3fcbd178ec4ff89d84))
* **release:** recover immutable channel publication ([2bf72d5](https://github.com/metaneutrons/aros-tools/commit/2bf72d5326c16a80c1fb8834aaed63e76f65031f))
* **release:** resolve APT package dependencies in isolation ([7823f30](https://github.com/metaneutrons/aros-tools/commit/7823f3087e097531421673fc7307e8faac1d8dcf))
* **toolchain:** qualify CMake consumers from verified offline sources ([#225](https://github.com/metaneutrons/aros-tools/issues/225)) ([9ce99e8](https://github.com/metaneutrons/aros-tools/commit/9ce99e84590d16d67068209fbc8bde810bb46f1d))

## [0.3.9](https://github.com/metaneutrons/aros-tools/compare/v0.3.8...v0.3.9) (2026-09-22)


### Bug Fixes

* **release:** accept stable release booleans ([#218](https://github.com/metaneutrons/aros-tools/issues/218)) ([a77eea5](https://github.com/metaneutrons/aros-tools/commit/a77eea59760635875a9dee5ed5b4d4b1941d59a1))

## [0.3.8](https://github.com/metaneutrons/aros-tools/compare/v0.3.7...v0.3.8) (2026-09-22)


### Bug Fixes

* **release:** isolate draft API diagnostics ([526cf84](https://github.com/metaneutrons/aros-tools/commit/526cf845814f25c135a53cfb45d82cd40e0bcf2b))

## [0.3.7](https://github.com/metaneutrons/aros-tools/compare/v0.3.6...v0.3.7) (2026-09-21)


### Bug Fixes

* **release:** bind draft creation to API response ([b993aa4](https://github.com/metaneutrons/aros-tools/commit/b993aa490db8835e82cef0501316dd3a94279101))

## [0.3.6](https://github.com/metaneutrons/aros-tools/compare/v0.3.5...v0.3.6) (2026-09-21)


### Bug Fixes

* **release:** retry draft discovery and keyless signing ([#212](https://github.com/metaneutrons/aros-tools/issues/212)) ([ae23e5b](https://github.com/metaneutrons/aros-tools/commit/ae23e5b362eefd0b992f2ff6f2a58be19cf41acd))

## [0.3.5](https://github.com/metaneutrons/aros-tools/compare/v0.3.4...v0.3.5) (2026-09-21)


### Bug Fixes

* **release:** recover draft create exit status ([#210](https://github.com/metaneutrons/aros-tools/issues/210)) ([1bdad9d](https://github.com/metaneutrons/aros-tools/commit/1bdad9dc129925eec804a3dbc641525a0833d2ac))

## [0.3.4](https://github.com/metaneutrons/aros-tools/compare/v0.3.3...v0.3.4) (2026-09-21)


### Bug Fixes

* **release:** preserve draft retry under errexit ([3b19bb9](https://github.com/metaneutrons/aros-tools/commit/3b19bb942c4435b047c851a311ae36c4b31fe4f4))

## [0.3.3](https://github.com/metaneutrons/aros-tools/compare/v0.3.2...v0.3.3) (2026-09-21)


### Bug Fixes

* **release:** wait for newly created draft tag consistency ([efed2ae](https://github.com/metaneutrons/aros-tools/commit/efed2ae33e88d54a0981055f9af2dde2805e7d51))

## [0.3.2](https://github.com/metaneutrons/aros-tools/compare/v0.3.1...v0.3.2) (2026-09-21)


### Bug Fixes

* **release:** accept absent AUR package during preflight ([4773f54](https://github.com/metaneutrons/aros-tools/commit/4773f54c3b6dc7c11509cc4a0279e0ee0df102d7))
* **release:** finalize Release Please after final audit ([5d047da](https://github.com/metaneutrons/aros-tools/commit/5d047da9865ed01615f8f913fa990ac26e0a3d2c))
* **release:** retry transient cosign bootstrap failures ([6c20493](https://github.com/metaneutrons/aros-tools/commit/6c204939edf8c0e4defa89125d931475a571b4a4))

## [0.3.1](https://github.com/metaneutrons/aros-tools/compare/v0.3.0...v0.3.1) (2026-09-18)


### Bug Fixes

* **release:** separate tag identity from the governance read ([#197](https://github.com/metaneutrons/aros-tools/issues/197)) ([1c19b99](https://github.com/metaneutrons/aros-tools/commit/1c19b99e3fb2908fe69de73d50a23d5934d2410e))

## [0.3.0](https://github.com/metaneutrons/aros-tools/compare/v0.2.0...v0.3.0) (2026-09-17)


### ⚠ BREAKING CHANGES

* **release:** retire macOS Intel distribution target ([#182](https://github.com/metaneutrons/aros-tools/issues/182))
* remove legacy ccache command
* prevent false sccache cache clearing ([#163](https://github.com/metaneutrons/aros-tools/issues/163))

### Features

* **apt:** pin signing to one subkey per archive domain ([#16](https://github.com/metaneutrons/aros-tools/issues/16)) ([d08016c](https://github.com/metaneutrons/aros-tools/commit/d08016cae41f7eea62dc59f884fdae26aef04fe5))
* **board:** generate explicit model templates ([#137](https://github.com/metaneutrons/aros-tools/issues/137)) ([84d56dd](https://github.com/metaneutrons/aros-tools/commit/84d56dda5097b928efa6f600cf41ce46ea2938da))
* **cache:** add content-addressed GenMF generations ([#173](https://github.com/metaneutrons/aros-tools/issues/173)) ([8f9404f](https://github.com/metaneutrons/aros-tools/commit/8f9404fb45299215060f83b82a3810a00a20a27f))
* **cache:** add safe managed cache lifecycle controls ([c338d85](https://github.com/metaneutrons/aros-tools/commit/c338d85e8b8afe30f01fedb7ab42b0909877a212))
* **cache:** add source and patch cache operations ([7cf5b38](https://github.com/metaneutrons/aros-tools/commit/7cf5b38c067ee769a9e2c3bd3c42790a6fd45fe0))
* **cache:** add verified Cargo vendor generations ([#171](https://github.com/metaneutrons/aros-tools/issues/171)) ([dd60661](https://github.com/metaneutrons/aros-tools/commit/dd606612bea50fb07d6b79e1c398621483cbc206))
* **cache:** establish passive cache contracts and compiler policy ([97301ad](https://github.com/metaneutrons/aros-tools/commit/97301adc49ab7e979eacc2e4964d8fe1d3cbd9b4))
* **cache:** manage verified compiler archives ([#170](https://github.com/metaneutrons/aros-tools/issues/170)) ([80a8834](https://github.com/metaneutrons/aros-tools/commit/80a8834ff04f20a9a37bdccf1b342ac8dbfa06e9))
* **cli:** add structured inspection and completions ([#161](https://github.com/metaneutrons/aros-tools/issues/161)) ([67bba55](https://github.com/metaneutrons/aros-tools/commit/67bba55073c91f6a41287b0030ae4877fa2cc689))
* **cli:** make consumer arguments explicit ([03f7e20](https://github.com/metaneutrons/aros-tools/commit/03f7e207a9cd3d02a88c432f0b18e4bcd005103c))
* harden aros-tools for the initial public release ([3bde118](https://github.com/metaneutrons/aros-tools/commit/3bde1188161363a8c97d41bbda417bc7b8d858ce))
* make the CMake engine tools-owned ([#24](https://github.com/metaneutrons/aros-tools/issues/24)) ([a7aacea](https://github.com/metaneutrons/aros-tools/commit/a7aacea458ac679132a70cfc8aae7840042b9461))
* **release:** retire macOS Intel distribution target ([#182](https://github.com/metaneutrons/aros-tools/issues/182)) ([478e2b7](https://github.com/metaneutrons/aros-tools/commit/478e2b7de7ac76eb8077e91da77ca1daf0380e8f)), closes [#181](https://github.com/metaneutrons/aros-tools/issues/181)
* remove legacy ccache command ([2474bc3](https://github.com/metaneutrons/aros-tools/commit/2474bc3c89c21c80d23197c28ef63cd3c18603a4))
* **toolchain:** accept TCP-M1 local preview ([2bd8cd4](https://github.com/metaneutrons/aros-tools/commit/2bd8cd41b48d1215da23a5a8ec04b4696dcee63d))
* **toolchain:** add bounded store inventory ([#127](https://github.com/metaneutrons/aros-tools/issues/127)) ([e807bb5](https://github.com/metaneutrons/aros-tools/commit/e807bb5f764492657e017f8e7cfed12cecf79372))
* **toolchain:** add cancellation and work ownership guards ([#46](https://github.com/metaneutrons/aros-tools/issues/46)) ([6a0c951](https://github.com/metaneutrons/aros-tools/commit/6a0c951363db7605ea9765dea5888c0dd4abb315))
* **toolchain:** add deterministic native package writer ([#73](https://github.com/metaneutrons/aros-tools/issues/73)) ([7eac504](https://github.com/metaneutrons/aros-tools/commit/7eac504d4ba6fc3678cdf0e1aaebe83f9a4ae262))
* **toolchain:** add explicit read-only producer inspection ([#45](https://github.com/metaneutrons/aros-tools/issues/45)) ([1e34f7c](https://github.com/metaneutrons/aros-tools/commit/1e34f7c8b25789f3a84b8e59884e9241e150d993))
* **toolchain:** add managed import lifecycle controls ([#134](https://github.com/metaneutrons/aros-tools/issues/134)) ([c4a6199](https://github.com/metaneutrons/aros-tools/commit/c4a6199782056d10bb5f8c20cb06f1139f989bcc))
* **toolchain:** add native local lifecycle ([#60](https://github.com/metaneutrons/aros-tools/issues/60)) ([6f2956b](https://github.com/metaneutrons/aros-tools/commit/6f2956bcbde283732a134de0f1aad3a8cab470e9))
* **toolchain:** add non-executing producer foundation ([8ff86bf](https://github.com/metaneutrons/aros-tools/commit/8ff86bf31462a1d1c1dae70308a6d2f506ca6aa1))
* **toolchain:** audit recursive source material before execution ([#48](https://github.com/metaneutrons/aros-tools/issues/48)) ([9c104bb](https://github.com/metaneutrons/aros-tools/commit/9c104bb4785b07c1c259a08f20112ba39160fd67))
* **toolchain:** bind probes to poisoned environments ([#85](https://github.com/metaneutrons/aros-tools/issues/85)) ([295a999](https://github.com/metaneutrons/aros-tools/commit/295a99917fae4e609da91c6f2bfce45ebe88971b))
* **toolchain:** bind qualification evidence to release indexes ([#80](https://github.com/metaneutrons/aros-tools/issues/80)) ([e68b319](https://github.com/metaneutrons/aros-tools/commit/e68b31944d01b4e24d04c8369d98deb7a2ef9f56))
* **toolchain:** enforce recovery evidence policy ([#91](https://github.com/metaneutrons/aros-tools/issues/91)) ([4765c02](https://github.com/metaneutrons/aros-tools/commit/4765c02f9471299fa31fca64feab994ad8be5841))
* **toolchain:** execute compatibility command batches ([#88](https://github.com/metaneutrons/aros-tools/issues/88)) ([f583b45](https://github.com/metaneutrons/aros-tools/commit/f583b45c9c15b3cdaaf82ae6bc7f6a1738cb6ffa))
* **toolchain:** execute evidence-bound recovery packaging ([#93](https://github.com/metaneutrons/aros-tools/issues/93)) ([3a229c9](https://github.com/metaneutrons/aros-tools/commit/3a229c9ae76849393d9051edfcf298ca1b0d488f))
* **toolchain:** execute native compatibility phases ([#92](https://github.com/metaneutrons/aros-tools/issues/92)) ([edf5133](https://github.com/metaneutrons/aros-tools/commit/edf513358a4acbdf5d78007876fc76a1910c56f0))
* **toolchain:** expose closed Python compatibility environment ([#90](https://github.com/metaneutrons/aros-tools/issues/90)) ([5f44661](https://github.com/metaneutrons/aros-tools/commit/5f44661e174f38f47ca410b58cb9819e3080e47f))
* **toolchain:** expose native producer stages ([#96](https://github.com/metaneutrons/aros-tools/issues/96)) ([674962d](https://github.com/metaneutrons/aros-tools/commit/674962dc391e36343f66786d4eb8e59b6c1010c1))
* **toolchain:** extract verified compatibility roots ([#83](https://github.com/metaneutrons/aros-tools/issues/83)) ([cdf6454](https://github.com/metaneutrons/aros-tools/commit/cdf64543b4b301aa6d77dff1bf5ebf2d78b36106))
* **toolchain:** implement native input contracts ([89245f0](https://github.com/metaneutrons/aros-tools/commit/89245f082f3e55a063d24d28b8b70425c5d2cbca))
* **toolchain:** import and register verified local toolchains ([#132](https://github.com/metaneutrons/aros-tools/issues/132)) ([b434a24](https://github.com/metaneutrons/aros-tools/commit/b434a2422466cb577110742b68ca70d0abe004c3))
* **toolchain:** make native producer contracts explicit ([a5e6231](https://github.com/metaneutrons/aros-tools/commit/a5e623196c173781efeac10dd528505f5575b330))
* **toolchain:** persist compatibility probe reports ([#82](https://github.com/metaneutrons/aros-tools/issues/82)) ([1d0ccc3](https://github.com/metaneutrons/aros-tools/commit/1d0ccc3a2ae9943cf6e4b63d54a206dae5bed1cd))
* **toolchain:** prepare guarded isolated legacy Git views ([#51](https://github.com/metaneutrons/aros-tools/issues/51)) ([b862b11](https://github.com/metaneutrons/aros-tools/commit/b862b11ff8db367fc918ee595e89ef9cd69e2b70))
* **toolchain:** prepare independent relocation roots ([#84](https://github.com/metaneutrons/aros-tools/issues/84)) ([9a0d2fc](https://github.com/metaneutrons/aros-tools/commit/9a0d2fc9a8476e0447e3d4e99150e7d0597e24b4))
* **toolchain:** prepare isolated committed source snapshots ([#49](https://github.com/metaneutrons/aros-tools/issues/49)) ([90e582b](https://github.com/metaneutrons/aros-tools/commit/90e582b3896ff70d64e600cdbf9cc82d17efe313))
* **toolchain:** prepare tools-owned compatibility inputs ([#81](https://github.com/metaneutrons/aros-tools/issues/81)) ([c5abdec](https://github.com/metaneutrons/aros-tools/commit/c5abdec969ea651b82ec9cf80ff31605478f6b55))
* **toolchain:** require complete compatibility probe sets ([#86](https://github.com/metaneutrons/aros-tools/issues/86)) ([9909ce1](https://github.com/metaneutrons/aros-tools/commit/9909ce1fc6d221f23a3fdcbfd85a6be62c976632))
* **toolchain:** revalidate native collector resume ([#61](https://github.com/metaneutrons/aros-tools/issues/61)) ([9163172](https://github.com/metaneutrons/aros-tools/commit/91631720d2dc7fb699c0cdf8f902ddb8d6c74740))
* **toolchain:** seal compatibility host tools ([#89](https://github.com/metaneutrons/aros-tools/issues/89)) ([5f68e8d](https://github.com/metaneutrons/aros-tools/commit/5f68e8dd5dfd6ff676f9b25669d7a82e763b4171))
* **toolchain:** select coherent project release locks ([#133](https://github.com/metaneutrons/aros-tools/issues/133)) ([9e05f6d](https://github.com/metaneutrons/aros-tools/commit/9e05f6d8e3d83e11dfc852eba68d052452619fce))
* **toolchain:** validate bound compatibility inputs ([#87](https://github.com/metaneutrons/aros-tools/issues/87)) ([9eb52c7](https://github.com/metaneutrons/aros-tools/commit/9eb52c7620a84d4f6f092d7146af217828765035))
* **toolchain:** verify complete v1 release inventory ([#72](https://github.com/metaneutrons/aros-tools/issues/72)) ([0fa0a37](https://github.com/metaneutrons/aros-tools/commit/0fa0a37375afc00aafe2c848f1a2a58896d05512))
* **toolchain:** verify native package readback ([#71](https://github.com/metaneutrons/aros-tools/issues/71)) ([813c89f](https://github.com/metaneutrons/aros-tools/commit/813c89f8fe4d1468856e562c6df7d4b33103d79b))


### Bug Fixes

* accept canonical nested compatibility fetch markers ([253c11a](https://github.com/metaneutrons/aros-tools/commit/253c11a52af6c4eff8d0e3db2ea2d33b740bef79))
* **board:** contain TFTP deployments ([6c4ed7d](https://github.com/metaneutrons/aros-tools/commit/6c4ed7d62c0a9bc45d6e8baa7c740a70516bf4ad))
* **deps:** drop the cooldown key that invalidated the whole config ([#184](https://github.com/metaneutrons/aros-tools/issues/184)) ([5dcf58d](https://github.com/metaneutrons/aros-tools/commit/5dcf58d79fceef2d87a1469d5351094ab84b99d3))
* **deps:** patch rustls for RUSTSEC-2026-0285 ([#185](https://github.com/metaneutrons/aros-tools/issues/185)) ([1ac7d63](https://github.com/metaneutrons/aros-tools/commit/1ac7d634bd33ec75b73501a59dbb76ac1a754c35))
* **docs:** publish the canonical path through Cloudflare ([#25](https://github.com/metaneutrons/aros-tools/issues/25)) ([9be605c](https://github.com/metaneutrons/aros-tools/commit/9be605ca980cc673d698001e5ab12b2beaf034f4))
* **engine:** resolve product manifests from the selected tools engine ([#40](https://github.com/metaneutrons/aros-tools/issues/40)) ([e1cee6c](https://github.com/metaneutrons/aros-tools/commit/e1cee6cbadfa0038bd9db761c7fc8ed1c6f3d6df))
* **observability:** preserve machine diagnostic framing ([#160](https://github.com/metaneutrons/aros-tools/issues/160)) ([42999b9](https://github.com/metaneutrons/aros-tools/commit/42999b9450c580275bf8adb1117d3b3b29a9f0ee))
* prevent false sccache cache clearing ([#163](https://github.com/metaneutrons/aros-tools/issues/163)) ([41fe09c](https://github.com/metaneutrons/aros-tools/commit/41fe09c98dece5d9b56eee91d650ba23561040b1))
* **process:** sweep a child's process group before its PID is released ([#190](https://github.com/metaneutrons/aros-tools/issues/190)) ([a4e7705](https://github.com/metaneutrons/aros-tools/commit/a4e7705fd8f335d2f633b2cfe7d14640c5d0a1b6))
* **release:** accept generated release PR title ([876fdcc](https://github.com/metaneutrons/aros-tools/commit/876fdccaf75a7c85ac08e8783d483239d9d8d7e4))
* **release:** delegate signed APT publication to the central archive ([#39](https://github.com/metaneutrons/aros-tools/issues/39)) ([2f23c51](https://github.com/metaneutrons/aros-tools/commit/2f23c512ac3ae876701a12ad907402d5f6d26a63))
* **release:** match the producer container to the pinned toolchain ([#193](https://github.com/metaneutrons/aros-tools/issues/193)) ([6d0e363](https://github.com/metaneutrons/aros-tools/commit/6d0e363b686c489cad34192b779bc5bcf6c0d69d))
* **toolchain:** accept Cargo vendor checksum comments ([#62](https://github.com/metaneutrons/aros-tools/issues/62)) ([46b5a06](https://github.com/metaneutrons/aros-tools/commit/46b5a0658986aa1dd864616e96f20c8d9c913aed))
* **toolchain:** accept CMake-free compatibility sources ([#123](https://github.com/metaneutrons/aros-tools/issues/123)) ([d1d7be1](https://github.com/metaneutrons/aros-tools/commit/d1d7be127425ddb16e6881243aaf28f0090b3e48))
* **toolchain:** accept native lifecycle receipt contract ([#122](https://github.com/metaneutrons/aros-tools/issues/122)) ([654e63e](https://github.com/metaneutrons/aros-tools/commit/654e63ed53cf3127f4425d78330ca006e053b30f))
* **toolchain:** admit env to native compatibility closure ([#105](https://github.com/metaneutrons/aros-tools/issues/105)) ([bc254de](https://github.com/metaneutrons/aros-tools/commit/bc254de9ff13c2beabf43328109f169c4e554038))
* **toolchain:** admit gawk to compatibility closure ([#102](https://github.com/metaneutrons/aros-tools/issues/102)) ([9ac337a](https://github.com/metaneutrons/aros-tools/commit/9ac337a87f349e23667162a7485f62f834a24944))
* **toolchain:** allow repeated locked source use ([#63](https://github.com/metaneutrons/aros-tools/issues/63)) ([8a29fe4](https://github.com/metaneutrons/aros-tools/commit/8a29fe44d86ba036e34ca8cfdb103d3a4e291a72))
* **toolchain:** bind qualification evidence to release matrix ([#121](https://github.com/metaneutrons/aros-tools/issues/121)) ([2402118](https://github.com/metaneutrons/aros-tools/commit/2402118c251b0543b4d140253828e862584a42d7))
* **toolchain:** canonicalize unstable Gitiles source archives ([be764ef](https://github.com/metaneutrons/aros-tools/commit/be764ef58a7c1928a7b783e109773684c2aba9c7))
* **toolchain:** close CMake host compiler resolution ([#100](https://github.com/metaneutrons/aros-tools/issues/100)) ([dbe3fb3](https://github.com/metaneutrons/aros-tools/commit/dbe3fb3d3d1f9338fbc06ebda3767931a84e611c))
* **toolchain:** close compatibility replay host contracts ([#118](https://github.com/metaneutrons/aros-tools/issues/118)) ([13d5305](https://github.com/metaneutrons/aros-tools/commit/13d53059a4a809c1b7d23c8e9e580fbb3858704e))
* **toolchain:** close compatibility source graph ([4143886](https://github.com/metaneutrons/aros-tools/commit/41438862dfdf3ac4f3e02dbc26cc0dfbfd8d4da5))
* **toolchain:** close compatibility source inputs ([ccd2766](https://github.com/metaneutrons/aros-tools/commit/ccd27667542f25f9f9f18f9620e38386f4318ce0))
* **toolchain:** emit package members in lexical order ([#99](https://github.com/metaneutrons/aros-tools/issues/99)) ([a7a1643](https://github.com/metaneutrons/aros-tools/commit/a7a164356cf0cc1ac838be509214c0e651b8815b))
* **toolchain:** preserve upstream compatibility identity ([#120](https://github.com/metaneutrons/aros-tools/issues/120)) ([4e2ea87](https://github.com/metaneutrons/aros-tools/commit/4e2ea87cf31a8fdd6c9841c1eb7086f6d2218e53))
* **toolchain:** publish native candidates atomically ([#64](https://github.com/metaneutrons/aros-tools/issues/64)) ([9a5fa66](https://github.com/metaneutrons/aros-tools/commit/9a5fa66c7241f6a778b15e3b72db40240e7ea228))
* **toolchain:** seal bzip2 in compatibility closure ([#114](https://github.com/metaneutrons/aros-tools/issues/114)) ([3e4feee](https://github.com/metaneutrons/aros-tools/commit/3e4feee9ebab0d2e4a479c6b3d4c8c7a0c893531))
* **toolchain:** seal compatibility ports inputs ([#108](https://github.com/metaneutrons/aros-tools/issues/108)) ([28c79af](https://github.com/metaneutrons/aros-tools/commit/28c79af6a22400b677e64ac804847432d0f870ad))
* **toolchain:** seal complete compatibility host tools ([#101](https://github.com/metaneutrons/aros-tools/issues/101)) ([1e84170](https://github.com/metaneutrons/aros-tools/commit/1e84170e7e1c21285109be69cef11e6c0351d8d9))
* **toolchain:** seal configure host utility closure ([#104](https://github.com/metaneutrons/aros-tools/issues/104)) ([1d81de2](https://github.com/metaneutrons/aros-tools/commit/1d81de2f6c31550456d0c53ebd3fac27568a595e))
* **toolchain:** seal curl in compatibility closure ([#115](https://github.com/metaneutrons/aros-tools/issues/115)) ([5fe7597](https://github.com/metaneutrons/aros-tools/commit/5fe75970a3c2b3391491fba50edd4ffe16a30c73))
* **toolchain:** seal MetaMake autoconf closure ([935adf1](https://github.com/metaneutrons/aros-tools/commit/935adf11a4313110c0177ea8d153030c4b221deb))
* **toolchain:** seal tee in compatibility closure ([#116](https://github.com/metaneutrons/aros-tools/issues/116)) ([0e14ee8](https://github.com/metaneutrons/aros-tools/commit/0e14ee837eccde2b110c5fa561d8bd16f501962b))
* **toolchain:** seal upstream archive decompressors ([07687c7](https://github.com/metaneutrons/aros-tools/commit/07687c75f560d61c7b0abaa45c63a544973bbbe0))
* **toolchain:** seal upstream autotools in compatibility closure ([#103](https://github.com/metaneutrons/aros-tools/issues/103)) ([802acf0](https://github.com/metaneutrons/aros-tools/commit/802acf0d471fa7a9972f970d5726fa2c2cfa8350))
* **toolchain:** support nested upstream fetch markers ([963a9e8](https://github.com/metaneutrons/aros-tools/commit/963a9e8ceebf00c0572329e84df59378e65b57cf))
* **toolchain:** validate collector list symbols exactly ([#117](https://github.com/metaneutrons/aros-tools/issues/117)) ([f3b8868](https://github.com/metaneutrons/aros-tools/commit/f3b886823290e65cfeeea3332041b952f816b8b3))
* unanchor every .gitignore pattern ([#18](https://github.com/metaneutrons/aros-tools/issues/18)) ([e8fd9b9](https://github.com/metaneutrons/aros-tools/commit/e8fd9b98e1f83bb9c5c19fbb4b4a81a00572204f))

## [0.2.0](https://github.com/metaneutrons/aros-tools/compare/v0.1.0...v0.2.0) (2026-09-13)


### ⚠ BREAKING CHANGES

* prevent false sccache cache clearing ([#163](https://github.com/metaneutrons/aros-tools/issues/163))

### Features

* **apt:** pin signing to one subkey per archive domain ([#16](https://github.com/metaneutrons/aros-tools/issues/16)) ([d08016c](https://github.com/metaneutrons/aros-tools/commit/d08016cae41f7eea62dc59f884fdae26aef04fe5))
* **board:** generate explicit model templates ([#137](https://github.com/metaneutrons/aros-tools/issues/137)) ([84d56dd](https://github.com/metaneutrons/aros-tools/commit/84d56dda5097b928efa6f600cf41ce46ea2938da))
* **cache:** add content-addressed GenMF generations ([#173](https://github.com/metaneutrons/aros-tools/issues/173)) ([8f9404f](https://github.com/metaneutrons/aros-tools/commit/8f9404fb45299215060f83b82a3810a00a20a27f))
* **cache:** add safe managed cache lifecycle controls ([c338d85](https://github.com/metaneutrons/aros-tools/commit/c338d85e8b8afe30f01fedb7ab42b0909877a212))
* **cache:** add source and patch cache operations ([7cf5b38](https://github.com/metaneutrons/aros-tools/commit/7cf5b38c067ee769a9e2c3bd3c42790a6fd45fe0))
* **cache:** add verified Cargo vendor generations ([#171](https://github.com/metaneutrons/aros-tools/issues/171)) ([dd60661](https://github.com/metaneutrons/aros-tools/commit/dd606612bea50fb07d6b79e1c398621483cbc206))
* **cache:** establish passive cache contracts and compiler policy ([97301ad](https://github.com/metaneutrons/aros-tools/commit/97301adc49ab7e979eacc2e4964d8fe1d3cbd9b4))
* **cache:** manage verified compiler archives ([#170](https://github.com/metaneutrons/aros-tools/issues/170)) ([80a8834](https://github.com/metaneutrons/aros-tools/commit/80a8834ff04f20a9a37bdccf1b342ac8dbfa06e9))
* **cli:** add structured inspection and completions ([#161](https://github.com/metaneutrons/aros-tools/issues/161)) ([67bba55](https://github.com/metaneutrons/aros-tools/commit/67bba55073c91f6a41287b0030ae4877fa2cc689))
* **cli:** make consumer arguments explicit ([03f7e20](https://github.com/metaneutrons/aros-tools/commit/03f7e207a9cd3d02a88c432f0b18e4bcd005103c))
* harden aros-tools for the initial public release ([3bde118](https://github.com/metaneutrons/aros-tools/commit/3bde1188161363a8c97d41bbda417bc7b8d858ce))
* make the CMake engine tools-owned ([#24](https://github.com/metaneutrons/aros-tools/issues/24)) ([a7aacea](https://github.com/metaneutrons/aros-tools/commit/a7aacea458ac679132a70cfc8aae7840042b9461))
* **toolchain:** accept TCP-M1 local preview ([2bd8cd4](https://github.com/metaneutrons/aros-tools/commit/2bd8cd41b48d1215da23a5a8ec04b4696dcee63d))
* **toolchain:** add bounded store inventory ([#127](https://github.com/metaneutrons/aros-tools/issues/127)) ([e807bb5](https://github.com/metaneutrons/aros-tools/commit/e807bb5f764492657e017f8e7cfed12cecf79372))
* **toolchain:** add cancellation and work ownership guards ([#46](https://github.com/metaneutrons/aros-tools/issues/46)) ([6a0c951](https://github.com/metaneutrons/aros-tools/commit/6a0c951363db7605ea9765dea5888c0dd4abb315))
* **toolchain:** add deterministic native package writer ([#73](https://github.com/metaneutrons/aros-tools/issues/73)) ([7eac504](https://github.com/metaneutrons/aros-tools/commit/7eac504d4ba6fc3678cdf0e1aaebe83f9a4ae262))
* **toolchain:** add explicit read-only producer inspection ([#45](https://github.com/metaneutrons/aros-tools/issues/45)) ([1e34f7c](https://github.com/metaneutrons/aros-tools/commit/1e34f7c8b25789f3a84b8e59884e9241e150d993))
* **toolchain:** add managed import lifecycle controls ([#134](https://github.com/metaneutrons/aros-tools/issues/134)) ([c4a6199](https://github.com/metaneutrons/aros-tools/commit/c4a6199782056d10bb5f8c20cb06f1139f989bcc))
* **toolchain:** add native local lifecycle ([#60](https://github.com/metaneutrons/aros-tools/issues/60)) ([6f2956b](https://github.com/metaneutrons/aros-tools/commit/6f2956bcbde283732a134de0f1aad3a8cab470e9))
* **toolchain:** add non-executing producer foundation ([8ff86bf](https://github.com/metaneutrons/aros-tools/commit/8ff86bf31462a1d1c1dae70308a6d2f506ca6aa1))
* **toolchain:** audit recursive source material before execution ([#48](https://github.com/metaneutrons/aros-tools/issues/48)) ([9c104bb](https://github.com/metaneutrons/aros-tools/commit/9c104bb4785b07c1c259a08f20112ba39160fd67))
* **toolchain:** bind probes to poisoned environments ([#85](https://github.com/metaneutrons/aros-tools/issues/85)) ([295a999](https://github.com/metaneutrons/aros-tools/commit/295a99917fae4e609da91c6f2bfce45ebe88971b))
* **toolchain:** bind qualification evidence to release indexes ([#80](https://github.com/metaneutrons/aros-tools/issues/80)) ([e68b319](https://github.com/metaneutrons/aros-tools/commit/e68b31944d01b4e24d04c8369d98deb7a2ef9f56))
* **toolchain:** enforce recovery evidence policy ([#91](https://github.com/metaneutrons/aros-tools/issues/91)) ([4765c02](https://github.com/metaneutrons/aros-tools/commit/4765c02f9471299fa31fca64feab994ad8be5841))
* **toolchain:** execute compatibility command batches ([#88](https://github.com/metaneutrons/aros-tools/issues/88)) ([f583b45](https://github.com/metaneutrons/aros-tools/commit/f583b45c9c15b3cdaaf82ae6bc7f6a1738cb6ffa))
* **toolchain:** execute evidence-bound recovery packaging ([#93](https://github.com/metaneutrons/aros-tools/issues/93)) ([3a229c9](https://github.com/metaneutrons/aros-tools/commit/3a229c9ae76849393d9051edfcf298ca1b0d488f))
* **toolchain:** execute native compatibility phases ([#92](https://github.com/metaneutrons/aros-tools/issues/92)) ([edf5133](https://github.com/metaneutrons/aros-tools/commit/edf513358a4acbdf5d78007876fc76a1910c56f0))
* **toolchain:** expose closed Python compatibility environment ([#90](https://github.com/metaneutrons/aros-tools/issues/90)) ([5f44661](https://github.com/metaneutrons/aros-tools/commit/5f44661e174f38f47ca410b58cb9819e3080e47f))
* **toolchain:** expose native producer stages ([#96](https://github.com/metaneutrons/aros-tools/issues/96)) ([674962d](https://github.com/metaneutrons/aros-tools/commit/674962dc391e36343f66786d4eb8e59b6c1010c1))
* **toolchain:** extract verified compatibility roots ([#83](https://github.com/metaneutrons/aros-tools/issues/83)) ([cdf6454](https://github.com/metaneutrons/aros-tools/commit/cdf64543b4b301aa6d77dff1bf5ebf2d78b36106))
* **toolchain:** implement native input contracts ([89245f0](https://github.com/metaneutrons/aros-tools/commit/89245f082f3e55a063d24d28b8b70425c5d2cbca))
* **toolchain:** import and register verified local toolchains ([#132](https://github.com/metaneutrons/aros-tools/issues/132)) ([b434a24](https://github.com/metaneutrons/aros-tools/commit/b434a2422466cb577110742b68ca70d0abe004c3))
* **toolchain:** make native producer contracts explicit ([a5e6231](https://github.com/metaneutrons/aros-tools/commit/a5e623196c173781efeac10dd528505f5575b330))
* **toolchain:** persist compatibility probe reports ([#82](https://github.com/metaneutrons/aros-tools/issues/82)) ([1d0ccc3](https://github.com/metaneutrons/aros-tools/commit/1d0ccc3a2ae9943cf6e4b63d54a206dae5bed1cd))
* **toolchain:** prepare guarded isolated legacy Git views ([#51](https://github.com/metaneutrons/aros-tools/issues/51)) ([b862b11](https://github.com/metaneutrons/aros-tools/commit/b862b11ff8db367fc918ee595e89ef9cd69e2b70))
* **toolchain:** prepare independent relocation roots ([#84](https://github.com/metaneutrons/aros-tools/issues/84)) ([9a0d2fc](https://github.com/metaneutrons/aros-tools/commit/9a0d2fc9a8476e0447e3d4e99150e7d0597e24b4))
* **toolchain:** prepare isolated committed source snapshots ([#49](https://github.com/metaneutrons/aros-tools/issues/49)) ([90e582b](https://github.com/metaneutrons/aros-tools/commit/90e582b3896ff70d64e600cdbf9cc82d17efe313))
* **toolchain:** prepare tools-owned compatibility inputs ([#81](https://github.com/metaneutrons/aros-tools/issues/81)) ([c5abdec](https://github.com/metaneutrons/aros-tools/commit/c5abdec969ea651b82ec9cf80ff31605478f6b55))
* **toolchain:** require complete compatibility probe sets ([#86](https://github.com/metaneutrons/aros-tools/issues/86)) ([9909ce1](https://github.com/metaneutrons/aros-tools/commit/9909ce1fc6d221f23a3fdcbfd85a6be62c976632))
* **toolchain:** revalidate native collector resume ([#61](https://github.com/metaneutrons/aros-tools/issues/61)) ([9163172](https://github.com/metaneutrons/aros-tools/commit/91631720d2dc7fb699c0cdf8f902ddb8d6c74740))
* **toolchain:** seal compatibility host tools ([#89](https://github.com/metaneutrons/aros-tools/issues/89)) ([5f68e8d](https://github.com/metaneutrons/aros-tools/commit/5f68e8dd5dfd6ff676f9b25669d7a82e763b4171))
* **toolchain:** select coherent project release locks ([#133](https://github.com/metaneutrons/aros-tools/issues/133)) ([9e05f6d](https://github.com/metaneutrons/aros-tools/commit/9e05f6d8e3d83e11dfc852eba68d052452619fce))
* **toolchain:** validate bound compatibility inputs ([#87](https://github.com/metaneutrons/aros-tools/issues/87)) ([9eb52c7](https://github.com/metaneutrons/aros-tools/commit/9eb52c7620a84d4f6f092d7146af217828765035))
* **toolchain:** verify complete v1 release inventory ([#72](https://github.com/metaneutrons/aros-tools/issues/72)) ([0fa0a37](https://github.com/metaneutrons/aros-tools/commit/0fa0a37375afc00aafe2c848f1a2a58896d05512))
* **toolchain:** verify native package readback ([#71](https://github.com/metaneutrons/aros-tools/issues/71)) ([813c89f](https://github.com/metaneutrons/aros-tools/commit/813c89f8fe4d1468856e562c6df7d4b33103d79b))


### Bug Fixes

* accept canonical nested compatibility fetch markers ([253c11a](https://github.com/metaneutrons/aros-tools/commit/253c11a52af6c4eff8d0e3db2ea2d33b740bef79))
* **board:** contain TFTP deployments ([6c4ed7d](https://github.com/metaneutrons/aros-tools/commit/6c4ed7d62c0a9bc45d6e8baa7c740a70516bf4ad))
* **docs:** publish the canonical path through Cloudflare ([#25](https://github.com/metaneutrons/aros-tools/issues/25)) ([9be605c](https://github.com/metaneutrons/aros-tools/commit/9be605ca980cc673d698001e5ab12b2beaf034f4))
* **engine:** resolve product manifests from the selected tools engine ([#40](https://github.com/metaneutrons/aros-tools/issues/40)) ([e1cee6c](https://github.com/metaneutrons/aros-tools/commit/e1cee6cbadfa0038bd9db761c7fc8ed1c6f3d6df))
* **observability:** preserve machine diagnostic framing ([#160](https://github.com/metaneutrons/aros-tools/issues/160)) ([42999b9](https://github.com/metaneutrons/aros-tools/commit/42999b9450c580275bf8adb1117d3b3b29a9f0ee))
* prevent false sccache cache clearing ([#163](https://github.com/metaneutrons/aros-tools/issues/163)) ([41fe09c](https://github.com/metaneutrons/aros-tools/commit/41fe09c98dece5d9b56eee91d650ba23561040b1))
* **release:** accept generated release PR title ([876fdcc](https://github.com/metaneutrons/aros-tools/commit/876fdccaf75a7c85ac08e8783d483239d9d8d7e4))
* **release:** delegate signed APT publication to the central archive ([#39](https://github.com/metaneutrons/aros-tools/issues/39)) ([2f23c51](https://github.com/metaneutrons/aros-tools/commit/2f23c512ac3ae876701a12ad907402d5f6d26a63))
* **toolchain:** accept Cargo vendor checksum comments ([#62](https://github.com/metaneutrons/aros-tools/issues/62)) ([46b5a06](https://github.com/metaneutrons/aros-tools/commit/46b5a0658986aa1dd864616e96f20c8d9c913aed))
* **toolchain:** accept CMake-free compatibility sources ([#123](https://github.com/metaneutrons/aros-tools/issues/123)) ([d1d7be1](https://github.com/metaneutrons/aros-tools/commit/d1d7be127425ddb16e6881243aaf28f0090b3e48))
* **toolchain:** accept native lifecycle receipt contract ([#122](https://github.com/metaneutrons/aros-tools/issues/122)) ([654e63e](https://github.com/metaneutrons/aros-tools/commit/654e63ed53cf3127f4425d78330ca006e053b30f))
* **toolchain:** admit env to native compatibility closure ([#105](https://github.com/metaneutrons/aros-tools/issues/105)) ([bc254de](https://github.com/metaneutrons/aros-tools/commit/bc254de9ff13c2beabf43328109f169c4e554038))
* **toolchain:** admit gawk to compatibility closure ([#102](https://github.com/metaneutrons/aros-tools/issues/102)) ([9ac337a](https://github.com/metaneutrons/aros-tools/commit/9ac337a87f349e23667162a7485f62f834a24944))
* **toolchain:** allow repeated locked source use ([#63](https://github.com/metaneutrons/aros-tools/issues/63)) ([8a29fe4](https://github.com/metaneutrons/aros-tools/commit/8a29fe44d86ba036e34ca8cfdb103d3a4e291a72))
* **toolchain:** bind qualification evidence to release matrix ([#121](https://github.com/metaneutrons/aros-tools/issues/121)) ([2402118](https://github.com/metaneutrons/aros-tools/commit/2402118c251b0543b4d140253828e862584a42d7))
* **toolchain:** canonicalize unstable Gitiles source archives ([be764ef](https://github.com/metaneutrons/aros-tools/commit/be764ef58a7c1928a7b783e109773684c2aba9c7))
* **toolchain:** close CMake host compiler resolution ([#100](https://github.com/metaneutrons/aros-tools/issues/100)) ([dbe3fb3](https://github.com/metaneutrons/aros-tools/commit/dbe3fb3d3d1f9338fbc06ebda3767931a84e611c))
* **toolchain:** close compatibility replay host contracts ([#118](https://github.com/metaneutrons/aros-tools/issues/118)) ([13d5305](https://github.com/metaneutrons/aros-tools/commit/13d53059a4a809c1b7d23c8e9e580fbb3858704e))
* **toolchain:** close compatibility source graph ([4143886](https://github.com/metaneutrons/aros-tools/commit/41438862dfdf3ac4f3e02dbc26cc0dfbfd8d4da5))
* **toolchain:** close compatibility source inputs ([ccd2766](https://github.com/metaneutrons/aros-tools/commit/ccd27667542f25f9f9f18f9620e38386f4318ce0))
* **toolchain:** emit package members in lexical order ([#99](https://github.com/metaneutrons/aros-tools/issues/99)) ([a7a1643](https://github.com/metaneutrons/aros-tools/commit/a7a164356cf0cc1ac838be509214c0e651b8815b))
* **toolchain:** preserve upstream compatibility identity ([#120](https://github.com/metaneutrons/aros-tools/issues/120)) ([4e2ea87](https://github.com/metaneutrons/aros-tools/commit/4e2ea87cf31a8fdd6c9841c1eb7086f6d2218e53))
* **toolchain:** publish native candidates atomically ([#64](https://github.com/metaneutrons/aros-tools/issues/64)) ([9a5fa66](https://github.com/metaneutrons/aros-tools/commit/9a5fa66c7241f6a778b15e3b72db40240e7ea228))
* **toolchain:** seal bzip2 in compatibility closure ([#114](https://github.com/metaneutrons/aros-tools/issues/114)) ([3e4feee](https://github.com/metaneutrons/aros-tools/commit/3e4feee9ebab0d2e4a479c6b3d4c8c7a0c893531))
* **toolchain:** seal compatibility ports inputs ([#108](https://github.com/metaneutrons/aros-tools/issues/108)) ([28c79af](https://github.com/metaneutrons/aros-tools/commit/28c79af6a22400b677e64ac804847432d0f870ad))
* **toolchain:** seal complete compatibility host tools ([#101](https://github.com/metaneutrons/aros-tools/issues/101)) ([1e84170](https://github.com/metaneutrons/aros-tools/commit/1e84170e7e1c21285109be69cef11e6c0351d8d9))
* **toolchain:** seal configure host utility closure ([#104](https://github.com/metaneutrons/aros-tools/issues/104)) ([1d81de2](https://github.com/metaneutrons/aros-tools/commit/1d81de2f6c31550456d0c53ebd3fac27568a595e))
* **toolchain:** seal curl in compatibility closure ([#115](https://github.com/metaneutrons/aros-tools/issues/115)) ([5fe7597](https://github.com/metaneutrons/aros-tools/commit/5fe75970a3c2b3391491fba50edd4ffe16a30c73))
* **toolchain:** seal MetaMake autoconf closure ([935adf1](https://github.com/metaneutrons/aros-tools/commit/935adf11a4313110c0177ea8d153030c4b221deb))
* **toolchain:** seal tee in compatibility closure ([#116](https://github.com/metaneutrons/aros-tools/issues/116)) ([0e14ee8](https://github.com/metaneutrons/aros-tools/commit/0e14ee837eccde2b110c5fa561d8bd16f501962b))
* **toolchain:** seal upstream archive decompressors ([07687c7](https://github.com/metaneutrons/aros-tools/commit/07687c75f560d61c7b0abaa45c63a544973bbbe0))
* **toolchain:** seal upstream autotools in compatibility closure ([#103](https://github.com/metaneutrons/aros-tools/issues/103)) ([802acf0](https://github.com/metaneutrons/aros-tools/commit/802acf0d471fa7a9972f970d5726fa2c2cfa8350))
* **toolchain:** support nested upstream fetch markers ([963a9e8](https://github.com/metaneutrons/aros-tools/commit/963a9e8ceebf00c0572329e84df59378e65b57cf))
* **toolchain:** validate collector list symbols exactly ([#117](https://github.com/metaneutrons/aros-tools/issues/117)) ([f3b8868](https://github.com/metaneutrons/aros-tools/commit/f3b886823290e65cfeeea3332041b952f816b8b3))
* unanchor every .gitignore pattern ([#18](https://github.com/metaneutrons/aros-tools/issues/18)) ([e8fd9b9](https://github.com/metaneutrons/aros-tools/commit/e8fd9b98e1f83bb9c5c19fbb4b4a81a00572204f))

## 0.1.0 (2026-09-01)

### Features

* harden aros-tools for the initial public release ([3bde118](https://github.com/metaneutrons/aros-tools/commit/3bde1188161363a8c97d41bbda417bc7b8d858ce))

### Bug Fixes

* **release:** accept generated release PR title ([876fdcc](https://github.com/metaneutrons/aros-tools/commit/876fdccaf75a7c85ac08e8783d483239d9d8d7e4))
