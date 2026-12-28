# Changelog

## [0.1.85](https://github.com/wheregmis/threadlane/compare/v0.1.84...v0.1.85) (2026-12-28)


### Features

* **blood:** delegate bounded local Codex goals and review finished changes ([3b0a2ad](https://github.com/wheregmis/threadlane/commit/3b0a2ad6c9a3aac6b2d4860c95990c692357c374))
* **blood:** delegate tasks, run the whole team and review GitHub news ([471b8b5](https://github.com/wheregmis/threadlane/commit/471b8b52f35749e07beaf47ebc084492da369afc))


### Bug Fixes

* **hub:** recheck repository choices when accepting lead proposals ([7f0f6f2](https://github.com/wheregmis/threadlane/commit/7f0f6f21b0dd2d6cb08ec1e270924cf857e86950))
* **hub:** require leads to choose repositories before creating tasks ([bd189ca](https://github.com/wheregmis/threadlane/commit/bd189ca694649cdde4d1025570303fe09af03a9f))
* **hub:** require leads to choose repositories before creating tasks ([9c31105](https://github.com/wheregmis/threadlane/commit/9c311056a5c0e9c3414dc656f0a0282e0bdaffa1))


### CI

* build, test and lint the Blood app ([a5d3537](https://github.com/wheregmis/threadlane/commit/a5d353797a7293264ae88ac656fd547f05dec997))

## [0.1.84](https://github.com/wheregmis/threadlane/compare/v0.1.83...v0.1.84) (2026-12-24)


### Bug Fixes

* **hub:** a replayed lead wake or resume does not lift a later lost-host pause ([a2370bb](https://github.com/wheregmis/threadlane/commit/a2370bbf642d6ac95568adb03ade9e7ca3b7df91))
* **hub:** lead can resume and wake a review paused after lost-host runs ([a07950a](https://github.com/wheregmis/threadlane/commit/a07950ae8e60dd18777023d0db9021dc471ad434))
* **hub:** the lead can resume and wake a review paused after lost-host runs ([c3ddd9a](https://github.com/wheregmis/threadlane/commit/c3ddd9abf7f75a215bcda01cd3e29cf49f11b0bc)), refs [#1007](https://github.com/wheregmis/threadlane/issues/1007)


### Build System

* **deps:** bump googleapis/release-please-action from 5.0.2 to 5.0.4 ([8666413](https://github.com/wheregmis/threadlane/commit/866641317a3c8423cba99bb3bf3cc4f0fb181aec))
* **deps:** bump hotpath from 0.33.3 to 0.34.0 ([5a1329c](https://github.com/wheregmis/threadlane/commit/5a1329c89629b794cefe73acdfaaec56bb79a77d))
* **deps:** bump iroh from 1.6.0 to 1.7.0 ([e46b379](https://github.com/wheregmis/threadlane/commit/e46b379ebf75ae1559647c3cb91c5c3ceac77820))
* **deps:** bump rusqlite from 0.43.0 to 0.44.0 ([88f52a6](https://github.com/wheregmis/threadlane/commit/88f52a673d93cc199149358ff0bc6e9100156846))
* **deps:** bump tracing from 0.1.44 to 0.1.45 ([804b7ac](https://github.com/wheregmis/threadlane/commit/804b7ace17dbbc27f79f0fd99d6f165aacd90df0))
* **deps:** bump tracing-subscriber from 0.3.23 to 0.3.24 ([7d3430d](https://github.com/wheregmis/threadlane/commit/7d3430d926ffa878bbd6ad8d6e9fb117708ab90d))

## [0.1.83](https://github.com/wheregmis/threadlane/compare/v0.1.82...v0.1.83) (2026-12-22)


### Bug Fixes

* **hub:** a call the classifier allows reports authorized-and-queued, not waiting on you ([e51a77a](https://github.com/wheregmis/threadlane/commit/e51a77a344678edbc2330fac16aedafcb5695c2a))
* **hub:** a repeat that waits on an earlier run's card defers its run; pending report repeats wait ([d5dc08c](https://github.com/wheregmis/threadlane/commit/d5dc08ca73197d341886f34221279a66140ddf7f)), closes [#1003](https://github.com/wheregmis/threadlane/issues/1003)
* **hub:** a repeat waits only on its own session's card for the same payload ([c1a1d6c](https://github.com/wheregmis/threadlane/commit/c1a1d6c90b826253afad43a4c612a7d260047754))
* **hub:** review replay separates pending, approved and declined; waits match their own card; advisory cards don't hold calls ([33f1b47](https://github.com/wheregmis/threadlane/commit/33f1b47180cb7fb78608ff4efa7b5103d59d4fee))
* **mcp,hub:** report owner-approval waits to agents as pending, not refused ([e44aedb](https://github.com/wheregmis/threadlane/commit/e44aedb24805ab4107ff397396e484e4c0064216))
* **mcp,hub:** report owner-approval waits to agents as pending, not refused ([ba537e6](https://github.com/wheregmis/threadlane/commit/ba537e6eb2b293e0ac22e32f6af171589ed2f964)), closes [#1003](https://github.com/wheregmis/threadlane/issues/1003)
* **models:** one backend failing to list models no longer blocks or fails the sync ([ac352ed](https://github.com/wheregmis/threadlane/commit/ac352ed6d3344eefe6917e435e40ae2cb385ca4f))
* **models:** one backend failing to list models no longer reads as a failed sync ([ce06058](https://github.com/wheregmis/threadlane/commit/ce060586615851a11455f08de2dc5a8a1d52aa95))

## [0.1.82](https://github.com/wheregmis/threadlane/compare/v0.1.81...v0.1.82) (2026-12-20)


### Features

* **hub:** enforce a project's pull request title convention ([616ea57](https://github.com/wheregmis/threadlane/commit/616ea574201f749aa2f7b2a61469e49d92747a6a))
* **hub:** enforce a project's pull request title convention ([e4e17f3](https://github.com/wheregmis/threadlane/commit/e4e17f384b7d3b276a84b65378bb4a2ddf0b0386)), closes [#1001](https://github.com/wheregmis/threadlane/issues/1001)


### Bug Fixes

* **hub:** read only plain prefix words from the PR title convention ([8d06095](https://github.com/wheregmis/threadlane/commit/8d06095fd61a0cc2a9502a34e2209350dcb6871c))
* **hub:** replay finished calls before the PR title check, parse each prefixes line ([3723ac8](https://github.com/wheregmis/threadlane/commit/3723ac868b2cff4d74143c05192762427a33fdaf))
* **opencode:** fall back to opencode when opencode2 is not installed ([f00ca58](https://github.com/wheregmis/threadlane/commit/f00ca58912bddbeb997d5d799b627ec5945afe54))
* **opencode:** run a configured program as given ([b5d02ed](https://github.com/wheregmis/threadlane/commit/b5d02ed3759e2ec19e8b5ac2cdcbbc2807b17707))

## [0.1.81](https://github.com/wheregmis/threadlane/compare/v0.1.80...v0.1.81) (2026-12-18)


### Features

* **hub:** choose the backend as well as the model for lead wake triage ([#992](https://github.com/wheregmis/threadlane/issues/992)) ([dd5eb44](https://github.com/wheregmis/threadlane/commit/dd5eb44f746e4d7af8486a9e5eff7f7fe4b56186))


### Bug Fixes

* **claude:** tell a run the full names of system tools it called bare, so a refused bare name is not read as a withheld tool ([#993](https://github.com/wheregmis/threadlane/issues/993), [#994](https://github.com/wheregmis/threadlane/issues/994)) ([dd5eb44](https://github.com/wheregmis/threadlane/commit/dd5eb44f746e4d7af8486a9e5eff7f7fe4b56186))


### Maintenance

* **release:** make Release Please see [#992](https://github.com/wheregmis/threadlane/issues/992) and [#994](https://github.com/wheregmis/threadlane/issues/994) ([dd5eb44](https://github.com/wheregmis/threadlane/commit/dd5eb44f746e4d7af8486a9e5eff7f7fe4b56186))

## [0.1.80](https://github.com/wheregmis/threadlane/compare/v0.1.79...v0.1.80) (2026-12-17)


### Features

* **hub:** cheap triage model for lead wakes ([d58e3e7](https://github.com/wheregmis/threadlane/commit/d58e3e7a81e634b7c286d9a3c0de79c1742a4327))
* **hub:** cheap triage model for lead wakes (stay silent or escalate) ([5f452a9](https://github.com/wheregmis/threadlane/commit/5f452a9fa7026b774bf0070bb1efe98482d47140))
* **hub:** skip a routine's lead wake when its inputs are unchanged ([5515bd5](https://github.com/wheregmis/threadlane/commit/5515bd564fa4f4f0a20af5d95a4ee368a8829637))


### CI

* run only fmt and clippy, drop tests from CI ([6cc1079](https://github.com/wheregmis/threadlane/commit/6cc1079b06a517849820ba1098895885729d5e79))

## [0.1.79](https://github.com/wheregmis/threadlane/compare/v0.1.78...v0.1.79) (2026-12-17)


### Bug Fixes

* **opencode:** call the opencode2 binary by default ([244362d](https://github.com/wheregmis/threadlane/commit/244362df9a3447247bd3b60d75cc35f952ed3438))
* **runner:** stop idle spaces waking each other's runners ([e5b80a1](https://github.com/wheregmis/threadlane/commit/e5b80a14695a578af9a22bad4cbb3f21b2712a98))
* stop idle hub CPU spin and call opencode2 ([93c1283](https://github.com/wheregmis/threadlane/commit/93c1283dc933d2eb0647c1064067aef836be7778))

## [0.1.78](https://github.com/wheregmis/threadlane/compare/v0.1.77...v0.1.78) (2026-12-17)


### Features

* **cli:** run the hub, spaces and workers from the threadlane command ([251e631](https://github.com/wheregmis/threadlane/commit/251e6311aedd5656e82d5a58f67d21a81478817c))
* **hub:** run several spaces in one service process ([86cd855](https://github.com/wheregmis/threadlane/commit/86cd855934f77415a68f04b7676b2542d21d0ba6))
* one primary hub per computer, with spaces and workers ([6190e62](https://github.com/wheregmis/threadlane/commit/6190e62c518d54974d0496d5dee2b8aa43b1cdf8))
* **runner:** share task slots across the spaces of one service ([789b4a1](https://github.com/wheregmis/threadlane/commit/789b4a116fc33edf40b5d02e98ada8275e83ea5a))
* workers join the primary, the desktop runs on the service, spaces move ([96c5aa4](https://github.com/wheregmis/threadlane/commit/96c5aa4d1e2f76dff2b5e5e7bf51f60c512bc96a))


### CI

* follow Forge's CI guide and update Forge to v0.2.2 ([cdef71e](https://github.com/wheregmis/threadlane/commit/cdef71e5d8878880c1dfa39ee0443bb79b88e7a6))
* follow Forge's CI guide for the store cache and toolchain ([5d22087](https://github.com/wheregmis/threadlane/commit/5d2208792858b4e791792afba43bf39bb813ee6a))
* update Forge to v0.2.2 ([1369899](https://github.com/wheregmis/threadlane/commit/136989900f3b28de18a6d6e609e028aff301455a))

## [0.1.77](https://github.com/wheregmis/threadlane/compare/v0.1.76...v0.1.77) (2026-12-16)


### Features

* keep a lost run's work, show host loss, back off repeated losses ([#953](https://github.com/wheregmis/threadlane/issues/953)) ([c7f92ba](https://github.com/wheregmis/threadlane/commit/c7f92ba80f3ce3e7d5ff5a8e9a30f5bccde5d0bd))


### Bug Fixes

* address review of host-loss recovery ([#953](https://github.com/wheregmis/threadlane/issues/953)) ([4dbebc9](https://github.com/wheregmis/threadlane/commit/4dbebc96a6ff6e849ec37fa9941422446044c430))
* **runner:** preserve ambiguous untracked work during cleanup ([a9bee88](https://github.com/wheregmis/threadlane/commit/a9bee88c627cc036caddf6abe9aeec5be4d4833b))


### Build System

* **deps:** bump dtolnay/rust-toolchain ([168039a](https://github.com/wheregmis/threadlane/commit/168039a046d54948222b4fbb56a935bafc0af45e))
* **deps:** bump dtolnay/rust-toolchain from df2a88e9fe4098bad09cb42c3dec7187f15861fc to d915a31d3cb64096b97269d1c7dd6373c82e7d31 ([d8f9c1f](https://github.com/wheregmis/threadlane/commit/d8f9c1f6dd3169701544026dac7e486ec1bce0e3))
* **deps:** bump googleapis/release-please-action from 5.0.0 to 5.0.2 ([e293e7b](https://github.com/wheregmis/threadlane/commit/e293e7b01c915eb503207ad3dc5d4fbbd5384644))
* **deps:** bump jiff from 1.1.0 to 1.1.1 ([0739dd9](https://github.com/wheregmis/threadlane/commit/0739dd93b09059120946eb38fbace8e84242d44c))
* **deps:** bump minisign-verify from 0.3.0 to 0.3.2 ([3eb266d](https://github.com/wheregmis/threadlane/commit/3eb266de355c7d6a5c82fd13168268213cb45044))
* **deps:** bump serde from 1.0.229 to 1.0.230 ([b2669f8](https://github.com/wheregmis/threadlane/commit/b2669f82979ecfdfe0ba23a8fc47219c1ed45f88))
* **deps:** bump serde_json from 1.0.154 to 1.0.157 ([b11b459](https://github.com/wheregmis/threadlane/commit/b11b45932399f0ba98f6eae31f8f825417b2ace6))
* **deps:** bump tokio from 1.54.1 to 1.54.2 ([1033af1](https://github.com/wheregmis/threadlane/commit/1033af1837e87daed1a10ea2abf9784092e23802))

## [0.1.76](https://github.com/wheregmis/threadlane/compare/v0.1.75...v0.1.76) (2026-12-14)


### Bug Fixes

* **desktop:** "needs you" counts only tasks that wait on you ([bf04142](https://github.com/wheregmis/threadlane/commit/bf041420f57779ecb386829ed6652c2367b7fa44))
* **runner:** tool clutter no longer keeps an ended task's worktrees ([9a7cfd4](https://github.com/wheregmis/threadlane/commit/9a7cfd411ad813060c81132625777def0d82315c))
* **skills:** address [#935](https://github.com/wheregmis/threadlane/issues/935) review follow-ups for skill update/remove ([464a9eb](https://github.com/wheregmis/threadlane/commit/464a9eb4c44f7b88dc12f331d57ca2d503c0b589))
* **skills:** retry failed startup recovery; block changes for bare offline workers ([abc5d71](https://github.com/wheregmis/threadlane/commit/abc5d71d3aa55be3b9d7110349610b293c363c2e))


### Performance Improvements

* **store:** seed routine usage with routine sessions only ([#942](https://github.com/wheregmis/threadlane/issues/942)) ([9923eb7](https://github.com/wheregmis/threadlane/commit/9923eb7ba176c9260c8aa6ab7d99a984d37f6a33))

## [0.1.75](https://github.com/wheregmis/threadlane/compare/v0.1.74...v0.1.75) (2026-12-13)


### Features

* give the lead stop, archive, delete and cleanup task tools ([d9ef2e6](https://github.com/wheregmis/threadlane/commit/d9ef2e61f7e083d27252203498bc0a44f2967fd3))
* give the lead stop, archive, delete and cleanup task tools ([8b61c47](https://github.com/wheregmis/threadlane/commit/8b61c47ffa8f7ac014385560a65fa203e2bb15a8)), closes [#914](https://github.com/wheregmis/threadlane/issues/914)
* list a task's reports and pull requests on its detail page ([#939](https://github.com/wheregmis/threadlane/issues/939)) ([1563340](https://github.com/wheregmis/threadlane/commit/15633408efff38394d4bc4cda4027632a4135e43))
* sanitized failure category and retry-safe flag on failed runs ([6810611](https://github.com/wheregmis/threadlane/commit/681061106481abf7837da844f72ec7e911c10aab))
* sanitized failure category and retry-safe flag on failed runs ([55044a6](https://github.com/wheregmis/threadlane/commit/55044a6ab91675dfa1e00b767596645dd901463d)), closes [#934](https://github.com/wheregmis/threadlane/issues/934)
* update and remove imported skills from Team → Skills ([b4a81ae](https://github.com/wheregmis/threadlane/commit/b4a81aecddcef21ca8b47ae4ccf80a26dd2ee650))
* update and remove imported skills from Team → Skills ([#907](https://github.com/wheregmis/threadlane/issues/907)) ([1986c03](https://github.com/wheregmis/threadlane/commit/1986c03caac817c1257eb7c3821f61941340816a))


### Bug Fixes

* **codex:** address review of the usage-limit reset ([#893](https://github.com/wheregmis/threadlane/issues/893)) ([529edd2](https://github.com/wheregmis/threadlane/commit/529edd2bcdf345381a6f8575e85a3403742bbcbe))
* **codex:** do not believe a usage-limit reset more than ten days away ([df7bf40](https://github.com/wheregmis/threadlane/commit/df7bf406da30a0e1251fe8bce7879bfe19276428))
* **codex:** do not believe a usage-limit reset more than ten days away ([e038b11](https://github.com/wheregmis/threadlane/commit/e038b114f945f51ed9219208053e4ea4762e99b4))
* **codex:** honor the confirmed usage-limit reset before retrying ([#893](https://github.com/wheregmis/threadlane/issues/893)) ([ee1e5ca](https://github.com/wheregmis/threadlane/commit/ee1e5cad081436f02fc5133205edf85ae945e7ee))
* **codex:** trust a usage-limit reset only when it is confirmed (continues [#896](https://github.com/wheregmis/threadlane/issues/896)) ([94b3e45](https://github.com/wheregmis/threadlane/commit/94b3e455b4d0bc30bc7dfae89a0fd04f416f2cb7))
* **desktop:** import Disableable for the PR output button ([ae5f4ba](https://github.com/wheregmis/threadlane/commit/ae5f4bacb835b37850c8b81d2bf5f74116646f4c))
* give review checkouts their own copies instead of links into the submitter's worktree ([97480a0](https://github.com/wheregmis/threadlane/commit/97480a0498354b74b475a98aa99c3e5502e3c682))
* give review checkouts their own copies instead of links into the submitter's worktree ([9a5d9ad](https://github.com/wheregmis/threadlane/commit/9a5d9ad742e740b661f664fc0c0af2c0c97a1feb)), closes [#933](https://github.com/wheregmis/threadlane/issues/933)
* perform an approved cleanup that lists more than 50 tasks ([884535d](https://github.com/wheregmis/threadlane/commit/884535d4447b69bc2b0d9955268992f22400b7f8))
* recover interrupted skill swaps and address review points on [#935](https://github.com/wheregmis/threadlane/issues/935) ([e2089e5](https://github.com/wheregmis/threadlane/commit/e2089e5118003ab76f8f9c7a03c5685de418a0ca))
* **runner:** clone review dependencies with fclonefileat on macOS ([443e4c4](https://github.com/wheregmis/threadlane/commit/443e4c4e5fcf6debc8ca668703ca8dc11e9c1498))
* show every task on delete cards and close task-admin races ([ee7fba1](https://github.com/wheregmis/threadlane/commit/ee7fba1e2dce2e6b66e770e0ff5db213c7c51089))
* **store:** keep retry_safe conservative for rejected hub requests and crash wrappers ([ff5cc92](https://github.com/wheregmis/threadlane/commit/ff5cc92d3218b9b39ea1a7c35a2ac3e2945ea7b6))
* **store:** leave pre-migration rename destinations unowned in the backfill ([013556f](https://github.com/wheregmis/threadlane/commit/013556f4a2a8945844ea068c5a758fa570e688fc))
* take only the tasks the cleanup card listed, and keep the user's stops ([136382c](https://github.com/wheregmis/threadlane/commit/136382c3152a15a9d5490c5e32e5d57d25c16b85))

## [0.1.74](https://github.com/wheregmis/threadlane/compare/v0.1.73...v0.1.74) (2026-12-11)


### Features

* hand dependent tasks their inputs and score reviews by agent, backend and model ([8ba29f6](https://github.com/wheregmis/threadlane/commit/8ba29f6ed0358468dd4d4c47657b8b19f2b54ac3))


### Bug Fixes

* list every prerequisite and point cut reports to list_tasks ([d662c9e](https://github.com/wheregmis/threadlane/commit/d662c9e65ee804cd3c0c7cb698d0eb5119240fc2))

## [0.1.73](https://github.com/wheregmis/threadlane/compare/v0.1.72...v0.1.73) (2026-12-11)


### Bug Fixes

* count only routine events in usage by routine and a run's routines ([aaf1b3d](https://github.com/wheregmis/threadlane/commit/aaf1b3db9b6187bcb8a2807297c21acd409c06fc))
* show a run that also took a follow-up under its routine ([f807f94](https://github.com/wheregmis/threadlane/commit/f807f943b4813aba93f6a6ca77cf11c2d7af2ea5))

## [0.1.72](https://github.com/wheregmis/threadlane/compare/v0.1.71...v0.1.72) (2026-12-11)


### Features

* bound oversized progress files in fresh task prompts ([#912](https://github.com/wheregmis/threadlane/issues/912)) ([f16196f](https://github.com/wheregmis/threadlane/commit/f16196fd6adbfd9c0704b64ff667cab65c349d58))
* let a routine watch a pull request and skip runs when it has not changed ([#910](https://github.com/wheregmis/threadlane/issues/910)) ([70c9f23](https://github.com/wheregmis/threadlane/commit/70c9f2389d4ef4967e10062d452b64246b62edd3))
* rank exact IDs and current-project work first in the #task picker ([#911](https://github.com/wheregmis/threadlane/issues/911)) ([c505255](https://github.com/wheregmis/threadlane/commit/c505255a46e800ef852ba89653cc80c6f886d03b))
* show active sibling tasks in delegated task context ([#908](https://github.com/wheregmis/threadlane/issues/908)) ([693464a](https://github.com/wheregmis/threadlane/commit/693464ad546113262d0e8a0eb80d6b86faa52afa))
* show token usage and reported cost by routine ([#909](https://github.com/wheregmis/threadlane/issues/909)) ([d7578fb](https://github.com/wheregmis/threadlane/commit/d7578fb3ec6c5a4f0d1d902d7ef12ca6baad6af6))


### Bug Fixes

* keep per-routine run history working with older hubs ([#904](https://github.com/wheregmis/threadlane/issues/904)) ([923498d](https://github.com/wheregmis/threadlane/commit/923498d1b994f5c20bfbcf51db142d3a229537b7))
* report imported skill files apart from provider readiness ([#906](https://github.com/wheregmis/threadlane/issues/906)) ([d276c39](https://github.com/wheregmis/threadlane/commit/d276c397310d34c8a7eb2355591ca7c7bcdeacc1))
* show every routine of a shared failed run in project history ([#905](https://github.com/wheregmis/threadlane/issues/905)) ([792c27b](https://github.com/wheregmis/threadlane/commit/792c27b8c7ab40842c1b401135b51fe29fcefbd9))

## [0.1.71](https://github.com/wheregmis/threadlane/compare/v0.1.70...v0.1.71) (2026-12-10)


### Features

* **desktop:** Import from GitHub in Team &gt; Skills ([7897e68](https://github.com/wheregmis/threadlane/commit/7897e68de32c0c0593a5fc9f672b29b9aa4f546c))
* **desktop:** Machines page lists each computer and each login once ([da4ab9b](https://github.com/wheregmis/threadlane/commit/da4ab9b9593ffe789c406171306b1ab7afb362c9))
* **desktop:** Machines page shows this computer once, with usage meters and inline task limits ([206c2e4](https://github.com/wheregmis/threadlane/commit/206c2e48663bfa0dd6d61663cb7395ee1c7534a2))
* **desktop:** preview a routine's next three runs before saving ([cd4d622](https://github.com/wheregmis/threadlane/commit/cd4d622ff535cfee9b32c1de9a7e6efa9a06e339))
* **hub:** import a reviewed Agent Plugins bundle from GitHub ([6a715b6](https://github.com/wheregmis/threadlane/commit/6a715b6f146d3d89678234688f70118dbad590e7))
* import a reviewed Agent Plugins bundle from GitHub ([6a33a8d](https://github.com/wheregmis/threadlane/commit/6a33a8d223e9ee44c00ed600b2ef8409adfb58a7))
* pause new tasks on a paired worker without unpairing it ([c25712d](https://github.com/wheregmis/threadlane/commit/c25712dd7e7578578cff450c7b6b29fe6e5ff6e9))
* pause new tasks on a paired worker without unpairing it ([#885](https://github.com/wheregmis/threadlane/issues/885)) ([e7d0ada](https://github.com/wheregmis/threadlane/commit/e7d0adad81d277f69e2e5ab2ecbc6a7125644c1f))
* project reference links that follow delegated tasks ([086ed13](https://github.com/wheregmis/threadlane/commit/086ed13eb8218063021132afc506c1e6ef9e6793))
* project reference links that follow delegated tasks ([#886](https://github.com/wheregmis/threadlane/issues/886)) ([5a65ea9](https://github.com/wheregmis/threadlane/commit/5a65ea97f388443447169edf0b4462d140af046c))
* show worker skill availability in the agent editor ([13e3f21](https://github.com/wheregmis/threadlane/commit/13e3f215bbfe837dd86bab5b1452401047532255))
* show worker skill availability in the agent editor ([#882](https://github.com/wheregmis/threadlane/issues/882)) ([d3e0b82](https://github.com/wheregmis/threadlane/commit/d3e0b8215a7c83304be850792983be03868523ec))


### Bug Fixes

* address review of worker skill availability ([#882](https://github.com/wheregmis/threadlane/issues/882)) ([4d154a0](https://github.com/wheregmis/threadlane/commit/4d154a09d6888d4033416ff05d36e77129683525))
* check reference link hosts and ports, show links on Chat, refresh after a save ([38b680b](https://github.com/wheregmis/threadlane/commit/38b680b19ed8c71571294f629fde731034f80b9f))
* **desktop:** a stand-in login is keyed on the machine its label names ([950cbd4](https://github.com/wheregmis/threadlane/commit/950cbd4051ced6ac2f542aade896f4177ef6527b))
* **desktop:** Machines page logins and counts hold up across spaces ([333271d](https://github.com/wheregmis/threadlane/commit/333271da51a8dd8f1dba180d69d66a2d500015cc))
* **desktop:** unnamed logins on different hubs stay apart ([3b53e87](https://github.com/wheregmis/threadlane/commit/3b53e870d5a14be9d5ba1c14accd1c94ef0e88f9))
* offer pause only for enrolled workers and clear its reason on resume ([9d762cd](https://github.com/wheregmis/threadlane/commit/9d762cdf211dc4edb995fbd6065d0c957875d0ae))


### Maintenance

* drop PR screenshots ([cd0f8e6](https://github.com/wheregmis/threadlane/commit/cd0f8e6ba34019a71ce8f8ba5045f2796482b226))
* drop PR screenshots ([6622223](https://github.com/wheregmis/threadlane/commit/662222323edcf7ed7f4e7cdf2f64eddee3e97293))
* PR screenshots (removed in the next commit) ([4c310e2](https://github.com/wheregmis/threadlane/commit/4c310e2d989c69ec0eb2627ef4e23f2fdc3107f9))
* PR screenshots (removed in the next commit) ([1422850](https://github.com/wheregmis/threadlane/commit/142285053eba6763eee2fa34ad7e9a7fa8c6fc05))

## [0.1.70](https://github.com/wheregmis/threadlane/compare/v0.1.69...v0.1.70) (2026-12-09)


### Features

* **backends:** emit BackendEvent::Thinking and show a Thinking state ([#858](https://github.com/wheregmis/threadlane/issues/858)) ([4b032c7](https://github.com/wheregmis/threadlane/commit/4b032c7b16932649456ba8c9e79eea17a8acb39c))
* **backends:** emit BackendEvent::Thinking from Claude and Codex ([#858](https://github.com/wheregmis/threadlane/issues/858)) ([6311368](https://github.com/wheregmis/threadlane/commit/631136827fd7000d7c7ca959efe98fca64e81ebd))
* **desktop:** add inline Lead presence row in chat ([9d71e4b](https://github.com/wheregmis/threadlane/commit/9d71e4bd13a5911b5ef3b127b56cecf255d90846)), closes [#855](https://github.com/wheregmis/threadlane/issues/855)
* **desktop:** add reply chip and context menu option in project conversations ([bdb1579](https://github.com/wheregmis/threadlane/commit/bdb1579e843154f682ecca7802df2c1a256b5962))
* **desktop:** carry the Lead's latest step, word Lead tool steps, fast-poll an awaited Lead ([baea275](https://github.com/wheregmis/threadlane/commit/baea2757b0b19821432a771e94ce8bcf060330b8))
* **desktop:** carry the Lead's latest step, word Lead tool steps, poll an awaited Lead every 2 s ([209bd5f](https://github.com/wheregmis/threadlane/commit/209bd5f777f650916407b862ffaeca65e6dc8105)), closes [#854](https://github.com/wheregmis/threadlane/issues/854)
* **desktop:** inline Lead presence row in chat transcript ([a5dd7df](https://github.com/wheregmis/threadlane/commit/a5dd7dffe40e81ec6fc9c4040f02b9f22ee1d43d))
* **desktop:** native task and PR cards in the Lead chat as the Lead acts ([#859](https://github.com/wheregmis/threadlane/issues/859)) ([a142267](https://github.com/wheregmis/threadlane/commit/a142267d96822b7d727c4c7ae16752ad49816bb3))
* **hub:** announce Lead acts (tasks, decisions, PR changes) on the live channel ([#859](https://github.com/wheregmis/threadlane/issues/859)) ([a40cff6](https://github.com/wheregmis/threadlane/commit/a40cff69a0eceb0b78ce42940549e4e97e4a4d25))
* live run-status push channel for Lead status ([#857](https://github.com/wheregmis/threadlane/issues/857)) ([e2c74ad](https://github.com/wheregmis/threadlane/commit/e2c74ad0dce98f5a3082085ae83d19fca102b6c6))
* optional token streaming of long direct Lead replies ([#860](https://github.com/wheregmis/threadlane/issues/860)) ([3f2240e](https://github.com/wheregmis/threadlane/commit/3f2240eb7afb632433059ff0825b5f85a776e500))


### Bug Fixes

* **#860:** stream send_message replies, race drafts, gate holds and old followers ([af5238c](https://github.com/wheregmis/threadlane/commit/af5238cc4aa5ae8102add6cd4b16ae0fc0d97dbe))
* address review of [#871](https://github.com/wheregmis/threadlane/issues/871) (testkit literal, lease check, draft retry, linger repaint) ([4298e74](https://github.com/wheregmis/threadlane/commit/4298e74f37fa9a2a0c8200ee61c6bb91435e4315))
* address review of live cards ([#859](https://github.com/wheregmis/threadlane/issues/859)) ([deef17e](https://github.com/wheregmis/threadlane/commit/deef17ef09149f617bc7fc84f7e3532fcf66bdb4))
* **desktop:** address PR [#874](https://github.com/wheregmis/threadlane/issues/874) reply review findings ([b9e6c06](https://github.com/wheregmis/threadlane/commit/b9e6c061dc917fcc58e2a76d2934c8be2d801d64))
* **desktop:** an older refresh no longer undoes a lead poll; a poll for a left conversation no longer blocks the open one ([82583ff](https://github.com/wheregmis/threadlane/commit/82583ffe604928f9f6702957b5d46b0b5f6e8923))
* **desktop:** bring the installed threadlane CLI to the app's build after an update ([1c89c75](https://github.com/wheregmis/threadlane/commit/1c89c75c76561459772576bf452e11100fef88d7))
* **desktop:** drop a space's live follower when it is unpaired ([#859](https://github.com/wheregmis/threadlane/issues/859)) ([b3366e2](https://github.com/wheregmis/threadlane/commit/b3366e228c7c82bbe10b44f9f7f1762aa833f133))
* **desktop:** drop unnecessary qualification (clippy) ([b1227ba](https://github.com/wheregmis/threadlane/commit/b1227ba2f3cd3ab597e90a6be3e79f9ee9e3ae67))
* **desktop:** harden reply Escape focus, hold guard, excerpt cap, and dispatch key recovery ([95154e7](https://github.com/wheregmis/threadlane/commit/95154e7d328474df0077bf8ef0955760f51e1db9))
* **desktop:** hold-for-machine notice counts the lead slot ([#856](https://github.com/wheregmis/threadlane/issues/856)) ([986d617](https://github.com/wheregmis/threadlane/commit/986d617712a439748b986456a6c94c45539cee42))
* **desktop:** keep the last lead status on a failed poll; an older project load no longer undoes a poll ([a3ae7f5](https://github.com/wheregmis/threadlane/commit/a3ae7f508dad2caedc06058e1cfc041acb6ea205))
* **desktop:** show "waiting for a free machine" only when no lead slot is free ([f3695ab](https://github.com/wheregmis/threadlane/commit/f3695abc2f39d8741567ac421d16281f2b20e894))
* **desktop:** show task page Timeline newest entries on top ([0af9754](https://github.com/wheregmis/threadlane/commit/0af9754278f796dc28d2be92b9ff280db0f24241))
* **desktop:** show task Timeline newest entries on top ([597e98f](https://github.com/wheregmis/threadlane/commit/597e98f82cec83320aea1ea8be3908ee3d0d358d))
* **hub:** fence lease ends by epoch and recheck pacing per draft ([#860](https://github.com/wheregmis/threadlane/issues/860)) ([fa41640](https://github.com/wheregmis/threadlane/commit/fa41640fd3511c1b3053876bbba8e3199b01aaa0))
* **install:** take the app's CLI lock while installing; say a failed CLI sync could not complete ([8ef59da](https://github.com/wheregmis/threadlane/commit/8ef59daacfa81942ba6966b0f4def758c3c5b589))
* **runner:** re-arm the draft timer after a failed send ([bec3cfc](https://github.com/wheregmis/threadlane/commit/bec3cfc317130995ca6538e591d11a462bbec7a2))
* **updater:** adopt a CLI an earlier installer wrote once its release's signed package proves it; list macOS bin folders for the app ([3dc9a54](https://github.com/wheregmis/threadlane/commit/3dc9a5425bca8966b3f221abc7107c5653e0a261))
* **updater:** adopt an older installer's CLI only when its bytes are a signed release's CLI and it is still the file the user confirmed, never running it; list a macOS custom bin folder before replacing its CLI ([fc30ebd](https://github.com/wheregmis/threadlane/commit/fc30ebdf9d34ce03789d99a102f5d676828dd745))
* **updater:** crash-safe CLI record and a timeout on --version ([1df9ff1](https://github.com/wheregmis/threadlane/commit/1df9ff111c11430d570c70aad49bea728c505414))
* **updater:** lock the CLI folder across processes for the whole sync, never restore a stale record, fail on an unreadable record ([3e00a85](https://github.com/wheregmis/threadlane/commit/3e00a85aa7b78d6c9b23b87aa4c298102d9f4cee))
* **updater:** never run or adopt an unrecorded CLI; catch the Linux CLI up from this build's signed package at start; serialize macOS cli-dirs registration ([b39f298](https://github.com/wheregmis/threadlane/commit/b39f29837c61dd7cd775b9c9230dc836ecc28a1f))
* **updater:** probe the staged CLI copy, not the bundle path; record and check the installed CLI's file identity ([0943fcb](https://github.com/wheregmis/threadlane/commit/0943fcbaa83faf501b908ed33f46ac7cfb0f472f))
* **updater:** record the release's CLI hash and version, never downgrade an unreadable CLI, sync the CLI before the Linux desktop swap, startup sync only from the macOS bundle ([a81dfde](https://github.com/wheregmis/threadlane/commit/a81dfdea57bcb70c8e786485a7d58f23fe1ef39d))
* **updater:** stop install.sh on a failed copy, serialize CLI syncs, recheck before the swap ([3d51e69](https://github.com/wheregmis/threadlane/commit/3d51e69cfa7136f564adcb2751c3f50d0251f1de))
* **updater:** update an older installer's CLI once the user confirms, never to an older build; record the staged CLI before install.sh moves it; probe only the copy staged beside the CLI ([c88882d](https://github.com/wheregmis/threadlane/commit/c88882d09ea508f41ea5df09800dc886a8fc860b))


### CI

* install Rust 1.100.1 through the pinned rust-toolchain action ([21be4db](https://github.com/wheregmis/threadlane/commit/21be4dbcde56c641bff47a8f7d20491734331cc7))
* run checks, tests and releases through forge ([a108901](https://github.com/wheregmis/threadlane/commit/a1089015a2048404da05c93b29f8644f168cdf77))
* run checks, tests and releases through forge, with cargo as fallback ([8277254](https://github.com/wheregmis/threadlane/commit/82772547420cf9ef56c83c0bc50f163a381f92fa))
* run tests with forge test --fast, and doctests on their own ([8fef3dc](https://github.com/wheregmis/threadlane/commit/8fef3dc9f4077ff1c6f2d960f112e7e7773605c6))
* run tests with plain forge test instead of --fast ([880f12d](https://github.com/wheregmis/threadlane/commit/880f12db97bbf3550fd3c5d135b9fd59ed113e42))


### Maintenance

* **deps:** bump actions/cache from 5 to 6 ([3c23185](https://github.com/wheregmis/threadlane/commit/3c231851f536c787a33b8aad1cd2223687990ca7))
* **deps:** bump dtolnay/rust-toolchain ([43effff](https://github.com/wheregmis/threadlane/commit/43effff6be3c4109f55e7db30e7c6c120fc777ed))
* **deps:** bump dtolnay/rust-toolchain from 6c977a6ca4077a0ceb28ffbe03f59d46e9ac8772 to df2a88e9fe4098bad09cb42c3dec7187f15861fc ([be22411](https://github.com/wheregmis/threadlane/commit/be22411def3b663dee2c8a16c68aef520275f3ac))
* **deps:** bump hotpath from 0.33.1 to 0.33.3 ([43efd69](https://github.com/wheregmis/threadlane/commit/43efd6956906514e364ae91ad341a52313b86d08))
* **deps:** bump iroh from 1.5.0 to 1.6.0 ([ede0bd8](https://github.com/wheregmis/threadlane/commit/ede0bd8be6a33d2bce28005a69acabd5b601ea4f))
* **deps:** bump jiff from 1.0.3 to 1.1.0 ([811b6cd](https://github.com/wheregmis/threadlane/commit/811b6cd2e7bf68f469f1cb57a120e965f5f3ac1b))
* **deps:** bump sha2 from 0.11.1 to 0.11.3 ([5cde03c](https://github.com/wheregmis/threadlane/commit/5cde03c989f40bda7b7801aeb951ffea685afd85))
* **deps:** bump ureq from 3.5.2 to 3.6.0 ([9247dd0](https://github.com/wheregmis/threadlane/commit/9247dd004496fdf130586ad91ce24da9e37f0c55))

## [0.1.69](https://github.com/wheregmis/threadlane/compare/v0.1.68...v0.1.69) (2026-12-08)


### Features

* change a registered repository's default branch ([0ecaab8](https://github.com/wheregmis/threadlane/commit/0ecaab86bd831de8051c567d511ec9208bfe6b4f))
* **desktop:** Machines rows say when a machine has no coding CLI logged in ([c45e23a](https://github.com/wheregmis/threadlane/commit/c45e23a723e23ea14e7c9a049510e901369f0f56))
* **desktop:** one legible typeface everywhere, a clearer type scale, and a lone decision shown open ([4932755](https://github.com/wheregmis/threadlane/commit/49327553bf9c6f4e874d18b61fc2f06f15d120a9))
* **hub:** a lead answers while every task slot is busy ([e2161b8](https://github.com/wheregmis/threadlane/commit/e2161b81350bd7a88c1912dd2076d2b61174bd3c))
* offer to move a task paused at a usage limit to another backend ([eb4b934](https://github.com/wheregmis/threadlane/commit/eb4b93472e2121180acdb2cd451e9cd1f35c1727))


### Bug Fixes

* **desktop:** a lead in its own slot no longer reads as over the limit ([cbfb060](https://github.com/wheregmis/threadlane/commit/cbfb06041eabcdf95e2cd728ea8c9df8faf610e0))
* **desktop:** a task asked with [@agent](https://github.com/agent) works in the project's repositories ([b84e336](https://github.com/wheregmis/threadlane/commit/b84e336327b5693f5d4f2e2ce1f55f44eebb463b))
* **desktop:** tasks asked with [@agent](https://github.com/agent) in chat get the project's repositories ([25f21f2](https://github.com/wheregmis/threadlane/commit/25f21f2842bd5bd074efd97d75d7a08fa0652315))
* **runner:** never prune task worktrees that hold unsaved work ([46a0b53](https://github.com/wheregmis/threadlane/commit/46a0b531deeffb0095936a19842ff4e8d4e40e48))


### Maintenance

* point the usage-limit switch comments at [#847](https://github.com/wheregmis/threadlane/issues/847) ([eca26d4](https://github.com/wheregmis/threadlane/commit/eca26d41b67dd56a9d30ab010d1147049f17dc08))

## [0.1.68](https://github.com/wheregmis/threadlane/compare/v0.1.67...v0.1.68) (2026-12-07)


### Features

* **desktop:** a failure stays beside the work until you close it ([de77ee5](https://github.com/wheregmis/threadlane/commit/de77ee5384cb697ddcefec273021abaccb73d786))
* **desktop:** give the chat side panel room, and say when a message waits for a machine ([e56a324](https://github.com/wheregmis/threadlane/commit/e56a324c791141c2f229a4c3ebf39d9f5f0ac76b))
* **desktop:** Home replaces Inbox, and the sidebar is about work ([a982e14](https://github.com/wheregmis/threadlane/commit/a982e14acaae03d0c27bd5bbcd38a7252415e66d))
* **desktop:** label project tabs, keep header actions steady, open the oldest decision in Inbox ([d513233](https://github.com/wheregmis/threadlane/commit/d51323374dd513487b685dec54082488da7ef498))
* **desktop:** one activity row per command, step lines in plain words, ids above card titles ([62c6123](https://github.com/wheregmis/threadlane/commit/62c6123aafc635c74e23fa6f2a8ef5b301e68ded))
* **desktop:** projects have three places: Conversation, Work, Setup ([d3ff9d0](https://github.com/wheregmis/threadlane/commit/d3ff9d0137e416166ebb58ce9ec175198234bf07))
* **desktop:** say what the sidebar's running dot means on hover ([5d1c6c1](https://github.com/wheregmis/threadlane/commit/5d1c6c1ed969fb131b8e40fbfd721d78f727f736))
* **desktop:** task page leads with where it stands, and repeats fold ([2d4c218](https://github.com/wheregmis/threadlane/commit/2d4c21818be8fd701fd5801810b0f292a344c1c7))
* **desktop:** Team page reads clearly: full-width mode note, plain locked reasons, permissions under the row ([3e5bde6](https://github.com/wheregmis/threadlane/commit/3e5bde630fad852c41bf4f80f391ee396adc9d5a))
* **desktop:** Threadlane theme and one status system ([6c458cf](https://github.com/wheregmis/threadlane/commit/6c458cf098503b959d8ec70d13eb693805e20e04))


### Bug Fixes

* address review on the Codex rules exclude ([1ea4a75](https://github.com/wheregmis/threadlane/commit/1ea4a7518cb1075f271576095287f6fb03597b20))
* **desktop:** address review of the UI rework ([e1d4b51](https://github.com/wheregmis/threadlane/commit/e1d4b51983f6845870bdce1e78cf8a1d070b88db))
* **desktop:** status text and pressed dark buttons keep 4.5:1 contrast ([c89f226](https://github.com/wheregmis/threadlane/commit/c89f22625b1d8c9bf420c5f1f60b8a8a203f4423))
* keep generated Codex rules out of the agent's own commits ([10ab012](https://github.com/wheregmis/threadlane/commit/10ab01287357e3df239ee99d35fafd8461967470))

## [0.1.67](https://github.com/wheregmis/threadlane/compare/v0.1.66...v0.1.67) (2026-12-02)


### CI

* publish release packages on a Linux runner ([852b84c](https://github.com/wheregmis/threadlane/commit/852b84cac03a22b8102be329901291d4e1ec8437))

## [0.1.66](https://github.com/wheregmis/threadlane/compare/v0.1.65...v0.1.66) (2026-12-02)


### Features

* surface cache reuse and rank space usage ([a78f7f8](https://github.com/wheregmis/threadlane/commit/a78f7f8058655598b755401e150833efec020707))


### Bug Fixes

* keep generated Codex rules out of task checkpoints ([1af5e2e](https://github.com/wheregmis/threadlane/commit/1af5e2e005ea6f7f8f1c9194d3a2149002a0d473))

## [0.1.65](https://github.com/wheregmis/threadlane/compare/v0.1.64...v0.1.65) (2026-12-02)


### Features

* show provider plan usage in the sidebar ([64b321f](https://github.com/wheregmis/threadlane/commit/64b321fcc25348ff835c7af1196572d95b037443))
* sync each backend's models and efforts for agent pickers ([b950316](https://github.com/wheregmis/threadlane/commit/b950316d37893bb1b5c4d14f46b5bc7e8ed11602))


### Code Refactoring

* make the hub the single authority for worker placement ([ea9e880](https://github.com/wheregmis/threadlane/commit/ea9e880b5c0484b244153597bcdc863cf0eef6d0))
* unify worker membership and lane claims ([62db93a](https://github.com/wheregmis/threadlane/commit/62db93ab6f1fa8b950d098d78fdc2ef53941dae4))

## [0.1.64](https://github.com/wheregmis/threadlane/compare/v0.1.63...v0.1.64) (2026-12-02)


### Features

* assign a task to the project agent team ([71cc104](https://github.com/wheregmis/threadlane/commit/71cc104800b8437e932e530460160fb26cb454ae))
* enroll remote workers from Add Machine ([2653c72](https://github.com/wheregmis/threadlane/commit/2653c72b7ef268ce687dc8b6647c5411f657ff29))
* enroll workers in a shared space pool ([6372435](https://github.com/wheregmis/threadlane/commit/637243516343ae3eafc22e7c4d9d86b1e71ded40))
* run project task lanes on paired machines ([8f62a4a](https://github.com/wheregmis/threadlane/commit/8f62a4ad85fb240d688802b38f3e6f966f48a6d9))


### Bug Fixes

* harden worker transport and enrollment after review ([9e4c868](https://github.com/wheregmis/threadlane/commit/9e4c8686de1c3c185e423aba0aedf9c830b6ebcc))
* redial the runner after an interrupted connection ([a17dab9](https://github.com/wheregmis/threadlane/commit/a17dab9be51a30be32312b3f79ad7199f5202844))
* scope worker affinity and expiry to network runner identities ([4875eb3](https://github.com/wheregmis/threadlane/commit/4875eb39860cbd30870493b747d86a0debd44980))
* show unavailable workers when the hub has no model backend ([6d97b3f](https://github.com/wheregmis/threadlane/commit/6d97b3f0e39adf09f19f75157a420aa6feed6ebe))


### Build System

* **deps:** bump anyhow from 1.0.104 to 1.0.105 ([5674daa](https://github.com/wheregmis/threadlane/commit/5674daa7591a2bfa98f7e6db7f0d48be06787aa2))
* **deps:** bump hotpath from 0.33.0 to 0.33.1 ([00346ed](https://github.com/wheregmis/threadlane/commit/00346ed6868974ad3f15785c19b798902190f341))
* **deps:** bump jiff from 1.0.2 to 1.0.3 ([e1ba55e](https://github.com/wheregmis/threadlane/commit/e1ba55e9235cd04f92922886954a212103085bc0))
* **deps:** bump toml from 1.2.2+spec-1.1.0 to 1.2.3+spec-1.1.0 ([ca3aaff](https://github.com/wheregmis/threadlane/commit/ca3aaff947a7276c81a1defeb7173950c4ed35f1))

## [0.1.63](https://github.com/wheregmis/threadlane/compare/v0.1.62...v0.1.63) (2026-12-02)


### Features

* add OpenCode 2 CLI backend ([35740f4](https://github.com/wheregmis/threadlane/commit/35740f4dd3b1eb975e63291cb387b7ca1bf54ecb))
* **permissions:** coarse capability gate, Lead github_cli, and zero approval cards in Autonomous ([2790eac](https://github.com/wheregmis/threadlane/commit/2790eacdfca7a4f60f31a3dcdd09a50ded43af54))
* **permissions:** Noop-style mode-aware hard gates and sync hub gh reads ([846b842](https://github.com/wheregmis/threadlane/commit/846b8420ab32cbf75df7e1c53d29a3c92c3fac59))


### Bug Fixes

* bound the notes review and say removed text is shown only in its preview ([e6ffaef](https://github.com/wheregmis/threadlane/commit/e6ffaeff1339a87b4901b02f50fd5cc1a304bb33))
* count spaced paths and submodule changes when deciding a task changed nothing ([c4fb847](https://github.com/wheregmis/threadlane/commit/c4fb847252283fbdd12277c5cc552fe0f869bbeb))
* **desktop:** populate unchanged field in task scroll benchmark fixture ([05545ae](https://github.com/wheregmis/threadlane/commit/05545ae32f3bc61be9b5e7287ed2a8c7463a0879))
* **desktop:** preserve task scroll anchor, initial estimates, and tall decision note reveal ([3567e2a](https://github.com/wheregmis/threadlane/commit/3567e2aa7f38702e8e2278d8a6c09a39e349a7ca))
* **desktop:** virtualize task page scrolling and isolate per-frame work ([d83973b](https://github.com/wheregmis/threadlane/commit/d83973bed4730f64ebc9c5e93ca1c67f9eaf23dd))
* explain lease-ended runs and pause a task after repeated lease endings ([df99cd4](https://github.com/wheregmis/threadlane/commit/df99cd4ae69d6135d3dc7447d2856a66e48c6ce3))
* explain lease-ended runs and pause a task after repeated lease endings ([03806df](https://github.com/wheregmis/threadlane/commit/03806dfe8595e93000d9a71a94126424b006f423)), closes [#792](https://github.com/wheregmis/threadlane/issues/792)
* hold a lease-ending pause on takeover and judge host liveness by its last report ([d61ce17](https://github.com/wheregmis/threadlane/commit/d61ce17a42cb27b046a79c85d6392d7f5d4fd2f8))
* keep a note edited past the read cut in its task's review ([5a7ff79](https://github.com/wheregmis/threadlane/commit/5a7ff7944ccd78d701922f83f39a0f13d4d957eb))
* leave out only a Reviewer's review-round notes from its task's change ([f0f786b](https://github.com/wheregmis/threadlane/commit/f0f786b2dba94cac98ed3798b4eaa5c264d9dc8a))
* **opencode:** save chat images under generated names ([0a37cc5](https://github.com/wheregmis/threadlane/commit/0a37cc5b5852c86689e931bdb3b628dfe0d09449))
* **permissions:** address PR [#805](https://github.com/wheregmis/threadlane/issues/805) review findings while keeping zero Autonomous cards ([892c0c1](https://github.com/wheregmis/threadlane/commit/892c0c1ce7ae686de248c5044b60b4a0f749116e))
* read at most 50 000 characters of each side of a task's note change ([530e0c5](https://github.com/wheregmis/threadlane/commit/530e0c5dfbac3db3277e7543a1e9545061485304))
* review a notes-only task from its notes, not an unrelated checkout ([e18d69a](https://github.com/wheregmis/threadlane/commit/e18d69a88a38d095fa387a62572c83e4aef06fba))
* review a notes-only task from its notes, not an unrelated checkout ([06fa514](https://github.com/wheregmis/threadlane/commit/06fa5141901ce3ad3044bbb2f2da92c3072571c8)), closes [#808](https://github.com/wheregmis/threadlane/issues/808)

## [0.1.62](https://github.com/wheregmis/threadlane/compare/v0.1.61...v0.1.62) (2026-11-30)


### Features

* merge tool merge_method parameter ([#795](https://github.com/wheregmis/threadlane/issues/795)) ([58ef2d3](https://github.com/wheregmis/threadlane/commit/58ef2d39810d48d3e1f91cf48e32ef78a5aa585c))

## [0.1.61](https://github.com/wheregmis/threadlane/compare/v0.1.60...v0.1.61) (2026-11-26)


### Features

* let a lead wake reopen a finished task in its own lane, session and branch ([#781](https://github.com/wheregmis/threadlane/issues/781)) ([cdc8b78](https://github.com/wheregmis/threadlane/commit/cdc8b78e9c0f98dca144f8ccb3650b7e0057e692))
* let task agents file issues in unregistered upstream repositories, approved by the user each time ([#780](https://github.com/wheregmis/threadlane/issues/780), [#779](https://github.com/wheregmis/threadlane/issues/779)) ([cdc8b78](https://github.com/wheregmis/threadlane/commit/cdc8b78e9c0f98dca144f8ccb3650b7e0057e692))


### Bug Fixes

* install test fake programs with cp so a spawn never hits ETXTBSY ([#783](https://github.com/wheregmis/threadlane/issues/783)) ([cdc8b78](https://github.com/wheregmis/threadlane/commit/cdc8b78e9c0f98dca144f8ccb3650b7e0057e692))
* let a queued task held by a usage limit be reassigned to another agent ([#778](https://github.com/wheregmis/threadlane/issues/778), [#776](https://github.com/wheregmis/threadlane/issues/776)) ([cdc8b78](https://github.com/wheregmis/threadlane/commit/cdc8b78e9c0f98dca144f8ccb3650b7e0057e692))
* wake a task once when its checks settle, not once per passed check ([#782](https://github.com/wheregmis/threadlane/issues/782)) ([cdc8b78](https://github.com/wheregmis/threadlane/commit/cdc8b78e9c0f98dca144f8ccb3650b7e0057e692))

## [0.1.60](https://github.com/wheregmis/threadlane/compare/v0.1.59...v0.1.60) (2026-11-25)


### Bug Fixes

* use jiff 1.0's Timestamp::to_zoned_datetime ([08edabc](https://github.com/wheregmis/threadlane/commit/08edabc0caecb3faea3367999c15e2757c837ede))


### Build System

* **deps:** bump clap from 4.6.8 to 4.6.9 ([b490eb9](https://github.com/wheregmis/threadlane/commit/b490eb958327edeeedd06a4e045b848e1e863165))
* **deps:** bump hotpath from 0.30.3 to 0.33.0 ([bf1e566](https://github.com/wheregmis/threadlane/commit/bf1e56629551c761c357e1a6ba21aee750f42d20))
* **deps:** bump iroh from 1.4.1 to 1.5.0 ([c088d4f](https://github.com/wheregmis/threadlane/commit/c088d4f79a513e08c7341102f7a0a83df3af092a))
* **deps:** bump jdx/mr-boxington-action from 1.7.3 to 1.7.4 ([f41a407](https://github.com/wheregmis/threadlane/commit/f41a40772aadc9663e6c4925a173649df7bbff62))
* **deps:** bump jiff from 0.2.45 to 1.0.2 ([71b6341](https://github.com/wheregmis/threadlane/commit/71b6341efdbab9b1ef547b7f56924a9b1946eb82))
* **deps:** bump minisign-verify from 0.2.5 to 0.3.0 ([9bfc9fb](https://github.com/wheregmis/threadlane/commit/9bfc9fb14d0ed8161b3cc24537b44a388fe1e19a))
* **deps:** bump toml from 1.2.1+spec-1.1.0 to 1.2.2+spec-1.1.0 ([793c855](https://github.com/wheregmis/threadlane/commit/793c855d04a78117804161a3895abb154d2969cb))
* **deps:** bump turso from 0.8.3 to 0.8.4 ([6f424be](https://github.com/wheregmis/threadlane/commit/6f424be9939596a9efc8de2cbfa061c3a3f9cc51))

## [0.1.59](https://github.com/wheregmis/threadlane/compare/v0.1.58...v0.1.59) (2026-11-24)


### Features

* **hub:** give the lead pr_readiness and a guarded merge ([#763](https://github.com/wheregmis/threadlane/issues/763)) ([12d0505](https://github.com/wheregmis/threadlane/commit/12d050502803d764fdccb7fc5f332c418a77b787))
* **hub:** lead PR readiness read and guarded merge ([#763](https://github.com/wheregmis/threadlane/issues/763)) ([53eb21a](https://github.com/wheregmis/threadlane/commit/53eb21a5155d02ab1c8091ba6831beffdb091d39))


### Bug Fixes

* **claude:** launch agents without the owner's personal Claude setup ([08f8aa9](https://github.com/wheregmis/threadlane/commit/08f8aa9561d0e58680a0bd40a03b9052a2742ca4))
* **desktop:** offer Restart hub when an app-started hub stays behind ([1a545a2](https://github.com/wheregmis/threadlane/commit/1a545a20ab82a2c87cba73dc5f6d3f76163905d0))
* **desktop:** offer Restart hub when an app-started hub stays behind, say when a hub is not the app's to restart ([e259f54](https://github.com/wheregmis/threadlane/commit/e259f54c29f1fdefd378bd6745f94defa94753a2))
* **hub:** count a lead session's context from its last message iteration, withdraw Dreaming history after a restart ([65927a7](https://github.com/wheregmis/threadlane/commit/65927a7c8740194b594c812387d1ab1f95bbc1d1))
* **hub:** count only readable choices so the decision feed's last page ends ([583fe93](https://github.com/wheregmis/threadlane/commit/583fe93168ae174d80b0a7cbe0d12c511fb9ca93))
* **hub:** count only readable choices so the decision feed's last page ends ([#757](https://github.com/wheregmis/threadlane/issues/757)) ([f627df4](https://github.com/wheregmis/threadlane/commit/f627df496d74db97bd00480d8bb74754c45a04b7))
* **hub:** follow-ups to [#758](https://github.com/wheregmis/threadlane/issues/758) — lead context from last message iteration, withdraw history after restart ([392c0c4](https://github.com/wheregmis/threadlane/commit/392c0c460129096128f1a89904e369f932e7a3db))
* **hub:** stop the lead rereading its preference history on every wake ([e0e53c4](https://github.com/wheregmis/threadlane/commit/e0e53c4fa2b41d7e7e5e3f94101469a3134f790e))

## [0.1.58](https://github.com/wheregmis/threadlane/compare/v0.1.57...v0.1.58) (2026-11-24)


### Features

* add create_tag to tag a verified commit without publishing a release ([#749](https://github.com/wheregmis/threadlane/issues/749)) ([8e96a5d](https://github.com/wheregmis/threadlane/commit/8e96a5db82a47f1ebb680136a12a4f9470d012b8))
* link PRs handled by a batch merge or mark_ready to the task's work ([#747](https://github.com/wheregmis/threadlane/issues/747)) ([8e96a5d](https://github.com/wheregmis/threadlane/commit/8e96a5db82a47f1ebb680136a12a4f9470d012b8))
* show why failed and abandoned runs ended in session review ([#751](https://github.com/wheregmis/threadlane/issues/751)) ([8e96a5d](https://github.com/wheregmis/threadlane/commit/8e96a5db82a47f1ebb680136a12a4f9470d012b8))


### Bug Fixes

* **hub:** name valid tool fields, cool usage limits 30 min, drop undeliverable reviews, mute mDNS log ([724b03e](https://github.com/wheregmis/threadlane/commit/724b03eb346dfabec70f60554b1c906fc9e29a2a))
* **hub:** tell a re-review what its earlier rounds asked for ([ad71558](https://github.com/wheregmis/threadlane/commit/ad7155848acfa39f4deafd57441a578bc1d0b3a8))
* keep the app's local hubs on the app's build and refuse a stale hub program before stopping a hub ([#752](https://github.com/wheregmis/threadlane/issues/752)) ([8e96a5d](https://github.com/wheregmis/threadlane/commit/8e96a5db82a47f1ebb680136a12a4f9470d012b8))

## [0.1.57](https://github.com/wheregmis/threadlane/compare/v0.1.56...v0.1.57) (2026-11-23)


### Features

* **client:** add decisions stats ([b63e691](https://github.com/wheregmis/threadlane/commit/b63e6914b427dfc0df12861a64bc547ad9bf3e6f))
* decline review threads with a reply, and diff PR reviews against the PR's base ([0479807](https://github.com/wheregmis/threadlane/commit/0479807006f0499b3f480d89850839bc6d26deba))
* **desktop,hub:** live execution feed, quick-create and direct board ([d1a6361](https://github.com/wheregmis/threadlane/commit/d1a6361203985c42b0f3b3962e9c728d2cf494fd))
* **desktop:** [@agent](https://github.com/agent) dispatch and #task picker in the composer ([a3fe3a3](https://github.com/wheregmis/threadlane/commit/a3fe3a3a571456035c5cfbe34bca9c0ba8a67b29))
* **desktop:** [@agent](https://github.com/agent) dispatch and #task picker in the composer ([681e352](https://github.com/wheregmis/threadlane/commit/681e352272c8b554864d893f22fc55261382e845))
* **desktop:** PR/CI strip and full-width in-place review ([72e6a03](https://github.com/wheregmis/threadlane/commit/72e6a03bc517bcb1fde431739bd602db497e3e7c))
* **gate:** run read-only github_cli checks without an approval card ([c734426](https://github.com/wheregmis/threadlane/commit/c7344267ac8f2b9c1773b0d1d91d1b6e1a338e86))
* **gate:** run read-only github_cli checks without an approval card ([0b58ba8](https://github.com/wheregmis/threadlane/commit/0b58ba8e3f08a2863883db4fd296af7874a78d02)), closes [#706](https://github.com/wheregmis/threadlane/issues/706)
* give each project one mode that its agents follow ([ded087c](https://github.com/wheregmis/threadlane/commit/ded087c850ec54fd134daaebc1f3b25676920772))
* **hub,runner:** attach_image forge tool posts a local screenshot on a PR ([239a333](https://github.com/wheregmis/threadlane/commit/239a3337a2cf731487d889f3fc6a1a7855ab912c))
* **hub,runner:** attach_image forge tool posts a local screenshot on a PR ([#735](https://github.com/wheregmis/threadlane/issues/735)) ([82ad102](https://github.com/wheregmis/threadlane/commit/82ad102d037eb47e073a6c5e3fd518bfdeb23d32))
* **hub:** count another requested task's pull request as own work ([d3f34f2](https://github.com/wheregmis/threadlane/commit/d3f34f20f0b7ee672bf0e0a02ecd985dc53b67d8))
* **hub:** finish_review checks partial / not_applicable with a required note ([a625ee6](https://github.com/wheregmis/threadlane/commit/a625ee6eadbb4f0a354dbd0d8395eb5a1faa7928))
* **hub:** finish_review checks partial / not_applicable with a required note ([c089553](https://github.com/wheregmis/threadlane/commit/c089553d83c9a2088b691d0d19740e1fad316776)), closes [#690](https://github.com/wheregmis/threadlane/issues/690)
* **hub:** let a requested task's own steps through the gate ([ab06864](https://github.com/wheregmis/threadlane/commit/ab068645165b9c851fa17ede9a95d3955b3d2432))
* **hub:** let task runs list tasks and the lead view issues and PRs ([e2cbf00](https://github.com/wheregmis/threadlane/commit/e2cbf002aa1b1fc23a63d1add80866c15238decc)), closes [#712](https://github.com/wheregmis/threadlane/issues/712) [#714](https://github.com/wheregmis/threadlane/issues/714)
* **hub:** live pull request and CI status for tasks ([f2f2358](https://github.com/wheregmis/threadlane/commit/f2f23583345d85c8745e6827f0cd64a0f6a57bad))
* **hub:** make standing rules cover the whole project ([30743f2](https://github.com/wheregmis/threadlane/commit/30743f2e2b01952fafddba7bb1e06c9af8453393))
* **hub:** review a tainted run's own draft instead of asking ([9a8aa8c](https://github.com/wheregmis/threadlane/commit/9a8aa8c781bad5e47d8c68894546f1d239df0a0a))
* **hub:** task runs list tasks; lead views issues and PRs read-only ([6f72517](https://github.com/wheregmis/threadlane/commit/6f72517d25512ad867e1327ae07f1b09d0b67d0c))
* one-line installer and README refresh ([666d711](https://github.com/wheregmis/threadlane/commit/666d7112ed87680a890313b3e351e88cb361a0c1))
* send proposals and limitation reports to a Later list ([1aba834](https://github.com/wheregmis/threadlane/commit/1aba834943da415dfec7ad14f923d91d43606d71))
* **skills:** add composable space skills library attachable to agents and tasks ([2377090](https://github.com/wheregmis/threadlane/commit/2377090b75aecfb17b5f885da668076bd5218a11))
* **store,hub:** add tiered task compaction and pruning engine ([de88c1b](https://github.com/wheregmis/threadlane/commit/de88c1b0320846c3ca59820bb8862ea376ae71c1))


### Bug Fixes

* **desktop,hub:** address [#729](https://github.com/wheregmis/threadlane/issues/729) review findings ([4fae587](https://github.com/wheregmis/threadlane/commit/4fae587eb46ff76ca2bb868768ebede1fdc13374))
* **desktop:** dispatch only picked @ chips, block images, retry only unstarted agents ([5c1a715](https://github.com/wheregmis/threadlane/commit/5c1a71530131db7af0db1e4df062e817187c7518))
* **desktop:** dispatch only picked @ chips, block images, retry only unstarted agents ([ae074ba](https://github.com/wheregmis/threadlane/commit/ae074ba7b830b2625b0a81360e8559bf91a0f2db))
* **desktop:** tie [@agent](https://github.com/agent) picks to their chip and reuse each dispatch's request key ([70584d6](https://github.com/wheregmis/threadlane/commit/70584d6e6a15fda54a4c0d777f59c4212cf87574))
* don't point PR reviews at origin/&lt;base&gt; when fetching it failed ([fd96e3e](https://github.com/wheregmis/threadlane/commit/fd96e3e323b0fa09709c2acca546cc6b4b2dda6b))
* **hub:** attach images a lead message names by path ([#733](https://github.com/wheregmis/threadlane/issues/733)) ([c88321b](https://github.com/wheregmis/threadlane/commit/c88321b9d13e6ba2014b8ff7dbfc4ec7faa44ebf))
* **hub:** budget, validate and batch lead path images ([#733](https://github.com/wheregmis/threadlane/issues/733)) ([49daa2a](https://github.com/wheregmis/threadlane/commit/49daa2a33b7f19cc4d2fc3d8e293d209bba84c8f))
* **hub:** keep saving progress while an approval waits ([b307492](https://github.com/wheregmis/threadlane/commit/b307492a7bfa90dbfdce113ea7f0be0c36a02287))
* **hub:** keep saving progress while an approval waits ([36eea95](https://github.com/wheregmis/threadlane/commit/36eea955acf3e2376d0c4ab72083db3703c2d875)), closes [#736](https://github.com/wheregmis/threadlane/issues/736)
* **hub:** let Always allow also answer matching cards already waiting ([cc6731f](https://github.com/wheregmis/threadlane/commit/cc6731fb9fe63bf62be9ddd34d3e1cc910304bb7))
* **hub:** let the lead see images a message names by path ([7473244](https://github.com/wheregmis/threadlane/commit/7473244e696a5bd29a7652ef1f9346f038be0300))
* **hub:** list project_sessions tasks compactly so a page holds 50+ ([e7b04bf](https://github.com/wheregmis/threadlane/commit/e7b04bf52550d9ea333687c9b9cec70a6215fad8))
* **hub:** pin own-work merges to the approved head and read every check run ([5d31b68](https://github.com/wheregmis/threadlane/commit/5d31b689a8fb52dd92f06200415f22b440445abd))
* **hub:** pin own-work merges to the approved head and refuse partial check pages ([cd093f1](https://github.com/wheregmis/threadlane/commit/cd093f14b97c77d8aad0e794b72c8d6ee921781e))
* **hub:** pr_review_status accepts owner/repo and PR URLs ([#704](https://github.com/wheregmis/threadlane/issues/704)) ([3f332a7](https://github.com/wheregmis/threadlane/commit/3f332a7d8097d360c16bcab4400c7a3342b274e3))
* **hub:** remove an ended task's worktrees once nothing in them would be lost ([b0ab879](https://github.com/wheregmis/threadlane/commit/b0ab87985a8e3ecfb46392495831d2829332fe7e))
* **hub:** resolve owner/repo and PR URLs in pr_review targets ([#704](https://github.com/wheregmis/threadlane/issues/704)) ([07764ae](https://github.com/wheregmis/threadlane/commit/07764ae3eccba54c574115bedbae32300bd37131))
* **hub:** retry an approved merge refused only because the base moved ([9d7cd8e](https://github.com/wheregmis/threadlane/commit/9d7cd8e8257f9abac6d820c3174d25d960dee1b7))
* **hub:** run ungated calls made after a gated call in the same turn ([96ea105](https://github.com/wheregmis/threadlane/commit/96ea10512ed577c22e34452ade7afe5ede6b9391))
* **hub:** run ungated calls made after a gated call in the same turn ([66ecbb3](https://github.com/wheregmis/threadlane/commit/66ecbb36bef0e75061ddb86eaa3d3777c536fc5a)), closes [#718](https://github.com/wheregmis/threadlane/issues/718)
* **memory:** stop preloading and auto-indexing task progress files ([72e3fef](https://github.com/wheregmis/threadlane/commit/72e3fef235c661bca8d22d5c4b32245ff805661b))
* refuse runs of ended tasks and see changes in ignore=all submodules ([6a62fd1](https://github.com/wheregmis/threadlane/commit/6a62fd1ff05e1dc2f4828553208673c082d2f995))
* **runner,hub:** merge main into shared task branches instead of rebasing ([#730](https://github.com/wheregmis/threadlane/issues/730)) ([59efc5c](https://github.com/wheregmis/threadlane/commit/59efc5c6b99b6d5ef0f265b54464fec62c7b5da4))
* **runner:** keep untracked files out of a timed-out run's commit ([8e3ccbe](https://github.com/wheregmis/threadlane/commit/8e3ccbe448ab0cbc62effc1f767ee5b93c192336))
* **runner:** keep untracked files out of a timed-out run's commit ([6a011e8](https://github.com/wheregmis/threadlane/commit/6a011e82138e9b06e859fb8546f49c014c34411c)), closes [#691](https://github.com/wheregmis/threadlane/issues/691)
* **runner:** keep worktrees with hidden untracked or stray dot files ([6dc3a8e](https://github.com/wheregmis/threadlane/commit/6dc3a8e3030d333824e53766b6e86d3098760d90))
* **runner:** merge stacked PRs through the async merge REST API ([5b106ed](https://github.com/wheregmis/threadlane/commit/5b106ed946e61c72a208dc06d8ee4112e09dd944))
* **runner:** merge stacked PRs through the async merge REST API ([#740](https://github.com/wheregmis/threadlane/issues/740)) ([c0c15aa](https://github.com/wheregmis/threadlane/commit/c0c15aa5d603461ca74926bcbad23455fb42cdcd))
* **runner:** parse the final merge poll and refuse a batch's async merge over open downstack PRs ([cabc2e5](https://github.com/wheregmis/threadlane/commit/cabc2e598432b573e60ec12c68d968f8c3264663))
* **runner:** tell the resumed run what an unfinished checkpoint left out ([7f63cee](https://github.com/wheregmis/threadlane/commit/7f63ceea556765db07323bc5627198d4ab642a51)), closes [#691](https://github.com/wheregmis/threadlane/issues/691)
* **skills:** address CodeRabbit findings on [#732](https://github.com/wheregmis/threadlane/issues/732) ([1d68883](https://github.com/wheregmis/threadlane/commit/1d68883e2e4ce43d016ac7a4f160ea6a9e1c6ac3))
* **skills:** make task mentions atomic and ignore stale skill loads ([6321bc9](https://github.com/wheregmis/threadlane/commit/6321bc9e3a03d7e206f157cd80f0a63bc9dce158))
* **store:** leave cancelled decisions out of stats, no rule hint for questions ([60c519f](https://github.com/wheregmis/threadlane/commit/60c519f2d65f9507218d6db3aeefae7fa728832b))

## [0.1.56](https://github.com/wheregmis/threadlane/compare/v0.1.55...v0.1.56) (2026-11-21)


### Bug Fixes

* **hub:** give review runs the task lane's memory tools ([#623](https://github.com/wheregmis/threadlane/issues/623)) ([c657f0d](https://github.com/wheregmis/threadlane/commit/c657f0dcb7ad088a18dd41238ff9c235fb6822fd))
* **hub:** offer pr_review_status to review runs ([#682](https://github.com/wheregmis/threadlane/issues/682)) ([2cca5c8](https://github.com/wheregmis/threadlane/commit/2cca5c82ee4f058fb2fb2740357ee8f01474dba1))
* **hub:** omit diff patches and repeated review feedback from listed session tasks ([a4a335d](https://github.com/wheregmis/threadlane/commit/a4a335d450837507962c3926c81e1df699e5191a))
* **hub:** retry a limitation report that failed to file ([7bbd258](https://github.com/wheregmis/threadlane/commit/7bbd2583657679e6f33883962d1437764c0d598f))

## [0.1.55](https://github.com/wheregmis/threadlane/compare/v0.1.54...v0.1.55) (2026-11-21)


### Features

* add routine history, project outputs and reusable review workflows ([7036450](https://github.com/wheregmis/threadlane/commit/70364505500fa37552501040db1844b9ffc2ec62))
* agent skill bindings (replaces [#561](https://github.com/wheregmis/threadlane/issues/561), merged with current main) ([1e40623](https://github.com/wheregmis/threadlane/commit/1e406237605f7463f53712154ef63f2e984a7476))
* **antigravity:** support plugin skills in agent profiles ([91778bb](https://github.com/wheregmis/threadlane/commit/91778bb1bc966c9b9e50929ac2f03f4cdacc794c))
* **desktop,client:** Inbox running tasks, model picker, space defaults, folder-first repos (supersedes [#560](https://github.com/wheregmis/threadlane/issues/560), [#562](https://github.com/wheregmis/threadlane/issues/562)) ([8468e4a](https://github.com/wheregmis/threadlane/commit/8468e4a57640435a3cd4fbec2a49e94f1116ebd2))
* **desktop:** add folder-first repository setup (T-0031) ([d5d1187](https://github.com/wheregmis/threadlane/commit/d5d11874e22cbf9857dbb34e77ead551eac379bf))
* **desktop:** elevate Chat panel with speaker cards, lead badges, and collapsible handoffs ([8e26802](https://github.com/wheregmis/threadlane/commit/8e26802450a2de29e318b3327bff6ee6cdba0074))
* **desktop:** Give review workflows a project tab ([096d889](https://github.com/wheregmis/threadlane/commit/096d889de829e81f6d4cfa8c3176b2f1498e69fe))
* **desktop:** Inspect historical agent memory versions ([e0748df](https://github.com/wheregmis/threadlane/commit/e0748df6a58a6e7aaddf16b71e5d1231918be956))
* **desktop:** interactive task dependency DAG and live agent topology canvas ([5ecf3d2](https://github.com/wheregmis/threadlane/commit/5ecf3d2a49f9c7f4e812ca218cf3f0d25b33d644))
* **desktop:** link #N references in the Inbox ([0333895](https://github.com/wheregmis/threadlane/commit/03338959e7a8c431ac18ec6b1f0767dd742adba2))
* **desktop:** link #N references in the Inbox ([3ef53a9](https://github.com/wheregmis/threadlane/commit/3ef53a9e98e2254887680666994fc387f206bce2))
* **desktop:** redesign Inbox triage and composer ([53723b4](https://github.com/wheregmis/threadlane/commit/53723b423e7d1ecfb340d4f3fd44b2cd02baf242))
* **desktop:** redesign Machines and Space usage ([1999cbb](https://github.com/wheregmis/threadlane/commit/1999cbb9285a0be76fbc53a734bf8412761c5093))
* **desktop:** redesign Team and Routines ([c28575c](https://github.com/wheregmis/threadlane/commit/c28575c41796eb9b31dc638594592b9a21fcb110))
* **desktop:** show each agent's backends and models on Team cards ([ff73456](https://github.com/wheregmis/threadlane/commit/ff73456c50bfbb00531d132f3e4f3b69c0971452)), closes [#629](https://github.com/wheregmis/threadlane/issues/629)
* **desktop:** Show outbox delivery health in space settings ([d7886bd](https://github.com/wheregmis/threadlane/commit/d7886bd71296857b95bb3a389d10789f4299fd5f))
* **desktop:** show provider-specific model choices in agent settings (T-0030) ([e0d5d28](https://github.com/wheregmis/threadlane/commit/e0d5d28736e907603426ed2a1f039c5445db7165))
* **desktop:** show running tasks in the Inbox (T-0027) ([e8e09ff](https://github.com/wheregmis/threadlane/commit/e8e09ff077b25e1622119a7279f99a040ddfc4ec))
* **desktop:** Show running tasks on the Inbox's Needs you tab ([de9e285](https://github.com/wheregmis/threadlane/commit/de9e285a923a780dc82aaa4f68d08c027fd5565a))
* **desktop:** start the hub of a space the app creates; hide General on Team ([0c8f34e](https://github.com/wheregmis/threadlane/commit/0c8f34e30f862cf29da37b849e52b7a91aaa34a2))
* **desktop:** suggest a default directory for new spaces (T-0033, T-0029) ([e4cd984](https://github.com/wheregmis/threadlane/commit/e4cd98446fcf827d460fe8b74e43e0acde1a890f))
* **desktop:** surface machine activity and redesign the composer ([b3c308c](https://github.com/wheregmis/threadlane/commit/b3c308ca5c587848a5e5e07b3c425f194f136178))
* **desktop:** tier 1 UI/UX triage, diff previews, and metadata formatting ([9efe1c2](https://github.com/wheregmis/threadlane/commit/9efe1c26a6240ffbd8962002537e0c95e211dcb6))
* **desktop:** Tooltips on the project tab bar's icon-only tabs ([6c63eb8](https://github.com/wheregmis/threadlane/commit/6c63eb8377ec67a43bd8c01702d8442f357b5ce0))
* **desktop:** UI/UX enhancements for navigation, shell, design tokens, and screen polish ([eef52f4](https://github.com/wheregmis/threadlane/commit/eef52f41a55272884257deb471df65f8ea99c01b))
* **dreaming:** learn project preferences and resume memory reviews ([929c44b](https://github.com/wheregmis/threadlane/commit/929c44bd7fa27a264785efb42950fac7f8e7c2d8))
* **dreaming:** structured task records and incremental session review ([852a06a](https://github.com/wheregmis/threadlane/commit/852a06a567f73ecd625eba852693a74a29600161))
* **forge:** add approval-gated label_issue tool ([885ed2d](https://github.com/wheregmis/threadlane/commit/885ed2d7f01417c2e6fade096a894968561ccdbf))
* **forge:** approval-gated label_issue tool for issue triage ([d57df46](https://github.com/wheregmis/threadlane/commit/d57df464b49d12c8f83d06dfc9466f175877ca0c))
* **forge:** assign_issue claims an issue before work starts ([c2356e2](https://github.com/wheregmis/threadlane/commit/c2356e27efae1b18dc19977191f20ff2f087d8b9))
* **gate:** open draft pull requests and push the task branch without asking ([ee7a9f0](https://github.com/wheregmis/threadlane/commit/ee7a9f052914e59a5c258656b903a9bf8cc82bf2))
* **hub:** ask before taking an issue someone else holds ([310b4b5](https://github.com/wheregmis/threadlane/commit/310b4b574a3502b3e19e0efe012be387de1f3bab))
* **hub:** ask the user before a gh fallback instead of stopping ([54461d7](https://github.com/wheregmis/threadlane/commit/54461d76136300bbca6e0583929b556e4bb3a7ca))
* **hub:** ask the user before a gh fallback instead of stopping ([77446aa](https://github.com/wheregmis/threadlane/commit/77446aa0ff31026b787c0c64201207acdef1b294))
* **hub:** Close a superseded pull request and delete its branch ([#613](https://github.com/wheregmis/threadlane/issues/613)) ([c2f6680](https://github.com/wheregmis/threadlane/commit/c2f6680082ac226b61358857ac881bfdad4e052c))
* **hub:** Edit an existing pull request's title and body ([#637](https://github.com/wheregmis/threadlane/issues/637), [#643](https://github.com/wheregmis/threadlane/issues/643)) ([38b8cc9](https://github.com/wheregmis/threadlane/commit/38b8cc992b24cc23d2a1949882a178218e8a8d4d))
* **hub:** learn lead preferences from Dreaming ([9bd8db1](https://github.com/wheregmis/threadlane/commit/9bd8db11a61e10a683a23062ae082419a8a4c11c))
* **hub:** let the lead retry a review that failed on configuration ([bfc376f](https://github.com/wheregmis/threadlane/commit/bfc376f8e2d88b10e70bd685a7e263f1ac4e91f1)), closes [#672](https://github.com/wheregmis/threadlane/issues/672)
* **hub:** Name an optional base branch when opening a task's pull request ([#636](https://github.com/wheregmis/threadlane/issues/636)) ([72096aa](https://github.com/wheregmis/threadlane/commit/72096aab3b0c684baa5f79303f3511b9cdd7deab))
* **hub:** Optional base branch for task pull requests ([54277a2](https://github.com/wheregmis/threadlane/commit/54277a246cb57838218886d7601f8c68abc0287b))
* **hub:** report Threadlane limitations from lead runs ([1894322](https://github.com/wheregmis/threadlane/commit/189432232054b843e0cc8b1e1274fc44b3b2b05a))
* **hub:** Resolve a review thread and request a fresh review ([#624](https://github.com/wheregmis/threadlane/issues/624)) ([ab0fb36](https://github.com/wheregmis/threadlane/commit/ab0fb36f6e1a053e9b662f3fab27f6077086956e))
* **hub:** review by default, follow finished pull requests, clean up worktrees ([45fdc38](https://github.com/wheregmis/threadlane/commit/45fdc3838439cc81dabec7beee63a727ae42e5c5))
* **hub:** show the hub's build commit and start time to every run ([ce03048](https://github.com/wheregmis/threadlane/commit/ce03048b608173b381faccd05542e09c506df81f))
* **hub:** show the hub's build commit and start time to every run ([f20fb06](https://github.com/wheregmis/threadlane/commit/f20fb067c53868fa3fa0d4c3a8d7f3d25c41d579)), closes [#652](https://github.com/wheregmis/threadlane/issues/652)
* remove project workflows ([9918835](https://github.com/wheregmis/threadlane/commit/991883554631cdcc62b0b81a2861587dd24e9cb6))
* restore in-app desktop and hub updates ([45caf91](https://github.com/wheregmis/threadlane/commit/45caf917c7f95e9e4cf455ec1e87c7e7c4dea831))
* **routines:** Skip overdue runs outside an owner-selected grace ([00d580b](https://github.com/wheregmis/threadlane/commit/00d580b574fe392c558d5480d664895b4a76300a))
* show publication eligibility and attach repositories to a task ([#616](https://github.com/wheregmis/threadlane/issues/616)) ([0a13cdf](https://github.com/wheregmis/threadlane/commit/0a13cdffa0c1ad144321c05d11708e0baf5fd8a5))
* **tasks:** keep a missing-repository blocker and attach without waking ([#625](https://github.com/wheregmis/threadlane/issues/625)) ([5358a29](https://github.com/wheregmis/threadlane/commit/5358a298de22c55022b46ea13a30f26136b11091))
* **tasks:** open the draft pull request early as the progress record ([4a48797](https://github.com/wheregmis/threadlane/commit/4a487979461f7b13cc307b94120618098716a25c))


### Bug Fixes

* **antigravity:** Cool a quota-limited account down until agy's reset time ([94023d3](https://github.com/wheregmis/threadlane/commit/94023d3a99f427483349e43e79904e37ab1c3703))
* **ci:** Release the hub directory lock on close ([6c3a935](https://github.com/wheregmis/threadlane/commit/6c3a9356546bf35b318eee2491b94c152c0da50d))
* **core:** a skill list that cannot be read skips bound skills instead of failing the run ([e11c003](https://github.com/wheregmis/threadlane/commit/e11c003fe9bb6b1002f027fa67b93bb9ce1e71e3))
* **core:** deny every gh subcommand that changes GitHub ([7a61d28](https://github.com/wheregmis/threadlane/commit/7a61d2868aa60102c5e569ed110ce723e5b4a927))
* **core:** skip an unresolvable bound skill with a warning instead of failing the run ([a80dd83](https://github.com/wheregmis/threadlane/commit/a80dd839c1fed53f96d2493abaeecbd21c175591))
* **desktop,client:** address [#560](https://github.com/wheregmis/threadlane/issues/560) review findings (T-0092) ([31181ae](https://github.com/wheregmis/threadlane/commit/31181ae14fc3a7dd5175dc63f2f5baae82ccf00e))
* **desktop,client:** address [#562](https://github.com/wheregmis/threadlane/issues/562) review findings (T-0108) ([782c543](https://github.com/wheregmis/threadlane/commit/782c543e4d6098c57203e9334eb6c4cabbd83613))
* **desktop:** add skills to Agent literals from [#556](https://github.com/wheregmis/threadlane/issues/556) topology tests ([7e74781](https://github.com/wheregmis/threadlane/commit/7e74781cc5ae41b8737d8b0b90ff860a7e3e3f2c))
* **desktop:** address PR [#556](https://github.com/wheregmis/threadlane/issues/556) review findings for DAG, Topology, and accessibility ([0a598f4](https://github.com/wheregmis/threadlane/commit/0a598f49033da74a124a77579ed83e93b01e963d))
* **desktop:** Coalesce overlapping refreshes ([116d4c0](https://github.com/wheregmis/threadlane/commit/116d4c04d44bb6102249eec2ec16daebedf4ec5f))
* **desktop:** declutter Inbox by folding quiet updates, capping sections, and tightening headers ([4977419](https://github.com/wheregmis/threadlane/commit/4977419ceec6b0512ca20a64e9b651fc2024cc99))
* **desktop:** enable 2D scrolling and top-align connected roots in graph views ([b772244](https://github.com/wheregmis/threadlane/commit/b772244eefca1827623e036b1ff74aff72dd2f28))
* **desktop:** Erase the focusable task form element type ([04f74c1](https://github.com/wheregmis/threadlane/commit/04f74c16612de403a8ab0bb1f59b1599ccbd88c7))
* **desktop:** Expose overflowing project tabs and guard deferred picker changes ([77eee3f](https://github.com/wheregmis/threadlane/commit/77eee3f23f64fc14bbd1ff02b94d8826ba8015d7))
* **desktop:** Focus the visible project composer from Tasks ([48aa551](https://github.com/wheregmis/threadlane/commit/48aa551d9d7bc2d7aeb78a92d54c0d6716225436))
* **desktop:** keep an empty task repository set empty ([f7e9d3b](https://github.com/wheregmis/threadlane/commit/f7e9d3be5df005ae73f5cfb7ff50b14f0b0a7e6b))
* **desktop:** keep approval card titles literal ([351fcc3](https://github.com/wheregmis/threadlane/commit/351fcc3392ad59a77c2a181c78381097a2e84aeb))
* **desktop:** keep approval detail lines literal ([f57f708](https://github.com/wheregmis/threadlane/commit/f57f708b58929b7177d6d7d1132392a618680ee5))
* **desktop:** keep chat scrollbars clear of content ([#574](https://github.com/wheregmis/threadlane/issues/574)) ([79bfd8e](https://github.com/wheregmis/threadlane/commit/79bfd8eb9ac41686cd2ca61b91a7a68a7d917fa5))
* **desktop:** Label the New Task form and restore focus ([8d17c89](https://github.com/wheregmis/threadlane/commit/8d17c890edfa4241fbbeba57b3857344cb821e06))
* **desktop:** leave backslash-escaped \#N references plain ([5878a0f](https://github.com/wheregmis/threadlane/commit/5878a0f73c179fbe0a1af5e05f29222d56a15898))
* **desktop:** leave backslash-escaped \#N references plain ([4c559f3](https://github.com/wheregmis/threadlane/commit/4c559f3c79edc47d1be6fa70e2967fa6fa884458))
* **desktop:** link #N only to an unambiguous repository ([0941bef](https://github.com/wheregmis/threadlane/commit/0941bef1a0821e4e9ccac858412a1f079c94c35f))
* **desktop:** Make chat history loading retryable ([1ebd7da](https://github.com/wheregmis/threadlane/commit/1ebd7da6d2906ef231e7d9c36b3f51a94b081fe0))
* **desktop:** Make the project chat rail responsive ([1a261d0](https://github.com/wheregmis/threadlane/commit/1a261d027e61b0d191f5d253db2e5f6d0d77e28b))
* **desktop:** Own paired hub rows in refresh futures ([3c207d0](https://github.com/wheregmis/threadlane/commit/3c207d0450808732d98fc4d00863b44321b447f0))
* **desktop:** Pass mutable app context when restoring focus ([17fd6c4](https://github.com/wheregmis/threadlane/commit/17fd6c49a3f00e91f7e83fba0994c5b3cdb99854))
* **desktop:** Preserve agent drafts across saves ([93687bb](https://github.com/wheregmis/threadlane/commit/93687bb29eb941880f232f889e4962525a9092d5))
* **desktop:** preserve explicit markdown links and validate ASCII in ISO timestamp parser ([946e9d4](https://github.com/wheregmis/threadlane/commit/946e9d4701ad28fac0c830a4ffbfc475cbcc2c0c))
* **desktop:** Reflow Routines, Team, and Review Workflow ([624a6ac](https://github.com/wheregmis/threadlane/commit/624a6ac9dff9a20db12ec1875b7457f702477290))
* **desktop:** Reload the Inbox timeline after a full refresh pass ([eb7227e](https://github.com/wheregmis/threadlane/commit/eb7227eb4258a192f455a2167b4442b6ce67026e))
* **desktop:** Team topology graph fills the available height ([9b899ed](https://github.com/wheregmis/threadlane/commit/9b899edff543dc80f722e709b61c3b6a45a0306b))
* **dreaming:** page answered choices newest first with no cap ([9671d3b](https://github.com/wheregmis/threadlane/commit/9671d3baca84e1c9ef38ff68cf8d7e77c3b83e5a))
* **dreaming:** page answered choices newest first with no cap ([dcf7969](https://github.com/wheregmis/threadlane/commit/dcf79697a672559e196d897c682eea4a6e3aed07)), closes [#621](https://github.com/wheregmis/threadlane/issues/621)
* **dreaming:** read task activity times before the task rows ([8a421ff](https://github.com/wheregmis/threadlane/commit/8a421ffc0f1f7a5015234f3b9b7742283fb9f13c))
* **dreaming:** suspend defaults while older evidence is unread ([4d860bd](https://github.com/wheregmis/threadlane/commit/4d860bd30b2ad164aeb63d518e974582a095ca77))
* **gate:** record a default-allowed answer as the system's, not the user's ([1a997a6](https://github.com/wheregmis/threadlane/commit/1a997a6b7dd5376f4c863611185188b5d2a58155))
* **hub,runner:** post task reviews on the pull request the task updated ([0f0b8cf](https://github.com/wheregmis/threadlane/commit/0f0b8cf3679c1d3f32fa2d14f0ba4226bac3ad2c))
* **hub,runner:** update a pull request in place instead of superseding it ([c00824d](https://github.com/wheregmis/threadlane/commit/c00824dcd0c46d03fd1a7a8da390e7cc6fc34904))
* **hub:** address review comments and format workspace for CI ([494a62f](https://github.com/wheregmis/threadlane/commit/494a62f1d15c5dfbfd42e4b7f6102f0e5a4da270))
* **hub:** answer parallel approval-gated calls without stopping the run ([8b38fd3](https://github.com/wheregmis/threadlane/commit/8b38fd3f0b1ec77d93bc245ad1eac2a449468311))
* **hub:** answer parallel approval-gated calls without stopping the run ([ef8e0d3](https://github.com/wheregmis/threadlane/commit/ef8e0d3dd237b6ea950de6d2d67196504ad214fa)), closes [#675](https://github.com/wheregmis/threadlane/issues/675)
* **hub:** count task-review approvals under every registration of a remote ([95c94cd](https://github.com/wheregmis/threadlane/commit/95c94cd8a946b36c7a5fdb37d28ad91b1353d09b))
* **hub:** Deliver a lead's reply to the owner's answer; keep the last valid stay_silent ([#604](https://github.com/wheregmis/threadlane/issues/604)) ([05189aa](https://github.com/wheregmis/threadlane/commit/05189aadb2ac4b017e16c572fbeed06e5a11c38f))
* **hub:** Give lead runs an explicit stay_silent outcome ([#604](https://github.com/wheregmis/threadlane/issues/604)) ([e45fb2b](https://github.com/wheregmis/threadlane/commit/e45fb2beaf1c1800d3e399b0cb83003d86fecefa))
* **hub:** Keep a Mac awake while the hub runs ([13bb5b9](https://github.com/wheregmis/threadlane/commit/13bb5b91475a7a6d4b7d163a8a1133b971c16ccb))
* **hub:** Keep a waiting run's final text and runner stop notice out of chat ([#612](https://github.com/wheregmis/threadlane/issues/612)) ([3eef795](https://github.com/wheregmis/threadlane/commit/3eef795c337bd621d65922b88f71032828ca830a))
* **hub:** keep millisecond precision in dream task updated_at ([72fbd76](https://github.com/wheregmis/threadlane/commit/72fbd7616d5691effa9462f0f89d721698225ed5))
* **hub:** Lead priority, tier 3 rule offers, keep-awake and honest operations metrics ([cb5b711](https://github.com/wheregmis/threadlane/commit/cb5b711ec38b2a93abf06bdb247bea853872bcbb))
* **hub:** Let project deletion proceed during GitHub reads ([9a61789](https://github.com/wheregmis/threadlane/commit/9a617898070a177368f72c6ebdbefc260b80c85a))
* **hub:** Let review runs read the reviewed project's memory ([#610](https://github.com/wheregmis/threadlane/issues/610)) ([f81400c](https://github.com/wheregmis/threadlane/commit/f81400c4d0d327e98a1f8503e29eb22669ec9d65))
* **hub:** list_tasks keeps the most recently finished tasks by end time ([382a02f](https://github.com/wheregmis/threadlane/commit/382a02fbc56eac3bdddb8f456d726e2d261f4948))
* **hub:** match task-review approvals on the canonical PR, not the registration ([acf8fd5](https://github.com/wheregmis/threadlane/commit/acf8fd56bd91f7f96c8672f1c4f652e560076036))
* **hub:** Offer a tier 3 standing rule only where it applies ([c096071](https://github.com/wheregmis/threadlane/commit/c09607121244a3077be53398068dbf74524bd8ac))
* **hub:** page large agent-facing tool results ([#563](https://github.com/wheregmis/threadlane/issues/563)) ([486e7ad](https://github.com/wheregmis/threadlane/commit/486e7ad38429e3ccd7575b0f1d0ca5639357383b))
* **hub:** Read tracked-PR activity outside the removal lock ([#620](https://github.com/wheregmis/threadlane/issues/620)) ([1a3f4da](https://github.com/wheregmis/threadlane/commit/1a3f4dadba26a907da7c40d1dc0c3c88ab2ef30a))
* **hub:** recover stuck tasks and fast-forward existing PRs ([788edf6](https://github.com/wheregmis/threadlane/commit/788edf617951ad448d7118a21407112a01d19749))
* **hub:** reject Antigravity skill bindings ([d068535](https://github.com/wheregmis/threadlane/commit/d068535f6825986de6464cac05f9b815512a9b0d))
* **hub:** remove the most frequent agent tool hiccups found in the dogfood data ([7dc6073](https://github.com/wheregmis/threadlane/commit/7dc607341d423a951daef0a146c3837d6e9078ba))
* **hub:** reuse PR reviews for the same head commit ([6045179](https://github.com/wheregmis/threadlane/commit/604517977a80a71696bd03905e59fe688ef528a4))
* **hub:** Say what changed in tracked-PR notifications ([#620](https://github.com/wheregmis/threadlane/issues/620)) ([fdbcba2](https://github.com/wheregmis/threadlane/commit/fdbcba2ba3f1937bacc88a9c97515f8765ef7add))
* **hub:** select scan reviewers and complete standalone PR verdicts ([debc55e](https://github.com/wheregmis/threadlane/commit/debc55e3571fe2d3c3da54d579aa2fd4e52f5b23))
* **hub:** tell a run its task was cancelled, and name the status when finish_task is refused ([ed842d2](https://github.com/wheregmis/threadlane/commit/ed842d2def93be54216158ac78aacdb39831aecc)), closes [#648](https://github.com/wheregmis/threadlane/issues/648)
* pin publish approval to the previewed commit ([81dbf2d](https://github.com/wheregmis/threadlane/commit/81dbf2dbe06a7cead40a5be707e9a9e45b0aa249))
* preserve workflow retries and render usage task links ([a4bcb5a](https://github.com/wheregmis/threadlane/commit/a4bcb5ae9524e66028a7ee644f2b4aaa93e8542c))
* **runner,antigravity:** hold tasks on quota and fall back to the default model ([335eb1e](https://github.com/wheregmis/threadlane/commit/335eb1eb276db3a3c5d1fcc5d3015e9277e53fd2))
* **runner:** Check the live branch ref before deleting a closed PR's branch ([10f29ee](https://github.com/wheregmis/threadlane/commit/10f29ee2afc2342fec38fa16e1e6b0e49f84320b))
* **runner:** collapse deferred-tool guard into match arm for clippy 1.95 ([fa9243e](https://github.com/wheregmis/threadlane/commit/fa9243e81aa15c3767b7361d3e2a5ee03fd2fafd))
* **runner:** isolate standalone PR review checkouts ([4ddfc88](https://github.com/wheregmis/threadlane/commit/4ddfc88911c4295bd397c9ba2c824b3eae10f65f))
* **runner:** Tell a task where its work from before a repository was attached is ([#616](https://github.com/wheregmis/threadlane/issues/616)) ([68ca275](https://github.com/wheregmis/threadlane/commit/68ca275feb9c89cd15a738497f7ba097e2e559d5))
* **skills:** address [#559](https://github.com/wheregmis/threadlane/issues/559) review — no skills on extra turns, plain codex app-server ([7001d72](https://github.com/wheregmis/threadlane/commit/7001d7220c6306b49922261903791468aa328962))
* **skills:** read-only card skills, partial skill listing, no skills on lead runs ([4369cbf](https://github.com/wheregmis/threadlane/commit/4369cbf4b4ca7b6f83b77506d7236403642cd053))
* **skills:** request a single Claude skill by name instead of a leading slash command ([1a36185](https://github.com/wheregmis/threadlane/commit/1a36185fab0fdb19613d6a2d9f41f80302ac274e))
* **skills:** request a single Claude skill by name, not as a leading slash command ([f2af2fe](https://github.com/wheregmis/threadlane/commit/f2af2fefe9ae946d14f359733fa13eb5fc9f6a50))
* **store,desktop:** Make operations metrics say what they mean ([01e3f7e](https://github.com/wheregmis/threadlane/commit/01e3f7e23e4ab800384a0bb3425d3aee346fb4fa))
* **store:** count session running totals once per run in usage ([d6f1a84](https://github.com/wheregmis/threadlane/commit/d6f1a84e2914a16d01efb7e1ad8233f0e9a05003))
* **store:** Count session running totals once per run in usage ([5920804](https://github.com/wheregmis/threadlane/commit/59208040e5c925f4a5c4f38d9d47e1c9d9f66c20))
* **store:** Offer lead lanes before task lanes when placing work ([70ffd7c](https://github.com/wheregmis/threadlane/commit/70ffd7c22833c2e29c1cb3121a6f01121827c8e4))
* **store:** Put only lead lanes you are waiting on ahead of task lanes ([55c6d22](https://github.com/wheregmis/threadlane/commit/55c6d2258739e6b66ecc9e5cc2634713d4b9c04b))
* treat run once as an explicit owner request ([b3b4a89](https://github.com/wheregmis/threadlane/commit/b3b4a894a9822bdfbdf7f083d9b0d20018be3c36))


### Performance Improvements

* **desktop:** cache parsed Prose markdown and cap project chat sidebar tasks ([530f39d](https://github.com/wheregmis/threadlane/commit/530f39dd3e2a5cd3271be5f8aa3c55d06c154362))
* **desktop:** Preserve cached chat projections while typing ([9454d35](https://github.com/wheregmis/threadlane/commit/9454d35fd23c8aea73a903f5e5bfc1367948b58e))
* **desktop:** Refresh paired hubs concurrently ([66c8d19](https://github.com/wheregmis/threadlane/commit/66c8d19ca6dc1d0a93641cafd3564688a1bf4008))
* **desktop:** Reuse ordered projections for long chats ([f82466e](https://github.com/wheregmis/threadlane/commit/f82466effbc8af6b87ca97124559200f04dc696f))
* **hub:** eliminate hub/store/runner bottlenecks and enable UI max_parallel selection ([f648919](https://github.com/wheregmis/threadlane/commit/f6489197f08a4d1920828a5a79ebc85d220650c4))
* **hub:** Page agent task listings in the database ([d8203ea](https://github.com/wheregmis/threadlane/commit/d8203eae269286370ade201f7d0aa21ed4a15401))
* reduce desktop refresh and journal overhead ([2e32280](https://github.com/wheregmis/threadlane/commit/2e3228073f7e0fb9f5f98e8704bcb35d846e9800))


### CI

* Compare Rust cache with Mr. Boxington on Linux ([f4a9183](https://github.com/wheregmis/threadlane/commit/f4a91835659ba55b9b8e753d3f443a1b9373f3f9))
* Use Mr. Boxington for Ubuntu checks ([c1635a1](https://github.com/wheregmis/threadlane/commit/c1635a1cf07aae57c98b52d639469310db6927bc))
* Use Mr. Boxington on Ubuntu and fix hub-lock flake ([d111ab7](https://github.com/wheregmis/threadlane/commit/d111ab70d44b6a53d9d9f1680c6809e1a0c984d3))


### Maintenance

* **store:** renumber review configuration migration to 0031 ([a84be8b](https://github.com/wheregmis/threadlane/commit/a84be8bb4ab8a8e7af9468738d5cd8d9a0885e34))

## [0.1.54](https://github.com/wheregmis/threadlane/compare/v0.1.53...v0.1.54) (2026-11-19)


### Features

* add Antigravity CLI backend ([#531](https://github.com/wheregmis/threadlane/issues/531)) ([87da207](https://github.com/wheregmis/threadlane/commit/87da20778d08badcf11e2c661f7cb3e7887688f6))
* ask UI agents to check their change in the real window ([#543](https://github.com/wheregmis/threadlane/issues/543)) ([5f32178](https://github.com/wheregmis/threadlane/commit/5f321781fad3c6d44de84caa708080eb3ad70b57))
* fail a run at once when the backend refuses its model ([#538](https://github.com/wheregmis/threadlane/issues/538)) ([5f32178](https://github.com/wheregmis/threadlane/commit/5f321781fad3c6d44de84caa708080eb3ad70b57))
* give runs room to finish and tell a retry to continue ([#539](https://github.com/wheregmis/threadlane/issues/539)) ([5f32178](https://github.com/wheregmis/threadlane/commit/5f321781fad3c6d44de84caa708080eb3ad70b57))
* let a new task end by opening a draft pull request ([#541](https://github.com/wheregmis/threadlane/issues/541)) ([5f32178](https://github.com/wheregmis/threadlane/commit/5f321781fad3c6d44de84caa708080eb3ad70b57))
* let agents mark a draft pull request ready for review ([988497b](https://github.com/wheregmis/threadlane/commit/988497b628dbba6d6e3c342c50edba944127633d))
* remind once about a decision still waiting after ten minutes ([#544](https://github.com/wheregmis/threadlane/issues/544)) ([5f32178](https://github.com/wheregmis/threadlane/commit/5f321781fad3c6d44de84caa708080eb3ad70b57))
* retry a failed task in one click ([#540](https://github.com/wheregmis/threadlane/issues/540)) ([5f32178](https://github.com/wheregmis/threadlane/commit/5f321781fad3c6d44de84caa708080eb3ad70b57))
* wake a task on CI of a pull request it commented on or merged ([#542](https://github.com/wheregmis/threadlane/issues/542)) ([5f32178](https://github.com/wheregmis/threadlane/commit/5f321781fad3c6d44de84caa708080eb3ad70b57))


### Bug Fixes

* claim a reminder only while its decision is pending ([a3aa0ab](https://github.com/wheregmis/threadlane/commit/a3aa0abbc3429121fd29ad070e8928226d8d3212))
* refuse a second registration of the same repository ([c2018ad](https://github.com/wheregmis/threadlane/commit/c2018ad3eb9264cef0d60358cceeca9e96ac5000))
* reject a draft pull request task without a repository ([ab7c3eb](https://github.com/wheregmis/threadlane/commit/ab7c3ebb2f3700798d6b4a13debb9db147f68461))
* send a decision's reminder once across restarts ([179c5a2](https://github.com/wheregmis/threadlane/commit/179c5a2b9c5d91a340892989fe9b1be43a59ea5a))


### Performance Improvements

* bound prompt excerpt work and avoid temporary transcript rows ([ebb689d](https://github.com/wheregmis/threadlane/commit/ebb689df323471acde3b787806daadc55480d21c))


### CI

* restore Release Please and Hotpath benchmarks ([7f14a01](https://github.com/wheregmis/threadlane/commit/7f14a018a3e610eb7dc0bbdffb5a8cb085648228))


### Maintenance

* **deps:** bump hotpath from 0.29.2 to 0.30.3 ([9664a2f](https://github.com/wheregmis/threadlane/commit/9664a2f287320d2f2e797e7122cc0155edcbf2fc))
* **deps:** bump hotpath-rs/hotpath/.github/workflows/hotpath-relay.yml ([1503cf7](https://github.com/wheregmis/threadlane/commit/1503cf79d6e8ba89932abf46f56e4e42f781d4ec))
* **deps:** bump hotpath-rs/hotpath/.github/workflows/hotpath-relay.yml from 0.29.2 to 0.30.3 ([88b5547](https://github.com/wheregmis/threadlane/commit/88b554711d72a630e64c97c55677b59a8efcff18))
* **deps:** bump log from 0.4.34 to 0.4.35 ([6df91b3](https://github.com/wheregmis/threadlane/commit/6df91b3b54ccb5a2b6e16d3292f96fe67d35882b))
* **deps:** bump notify from 8.2.0 to 8.2.1 ([4555523](https://github.com/wheregmis/threadlane/commit/45555237bade20e1271bca351367b6748d3891d3))
* **deps:** bump robius-open from `aea7a4f` to `9b235c3` ([6d4b28f](https://github.com/wheregmis/threadlane/commit/6d4b28fc093d68a49f4f55060c990170f3dfb2d6))
* **deps:** bump rustix from 1.1.5 to 1.1.6 ([5ad152f](https://github.com/wheregmis/threadlane/commit/5ad152f28db93b4a82465dd41a0ea6c2c7463819))
* **deps:** bump tokio from 1.53.2 to 1.53.3 ([b8255f4](https://github.com/wheregmis/threadlane/commit/b8255f48fa9a8fa051bdeb40e02ce2080bcc8a0b))
* **deps:** bump tokio from 1.54.0 to 1.54.1 ([6ca16c1](https://github.com/wheregmis/threadlane/commit/6ca16c1daef3c52fa38c11c50a219e4a939923bf))
* Fix hotpath-cloud workflow ([563b3c9](https://github.com/wheregmis/threadlane/commit/563b3c9ddae69d70968dd198c9b76cbf66c61a38))

## [0.1.53 and earlier](old/CHANGELOG.md)

See the archived changelog for releases through v0.1.53.
