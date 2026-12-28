# Changelog

## [0.2.0](https://github.com/mikedevnull/ferrisound/compare/v0.1.0...v0.2.0) (2026-12-28)


### Features

* add public /api/info endpoint for reader setup checks ([b984b3f](https://github.com/mikedevnull/ferrisound/commit/b984b3fb0e5bddde82c7adfe1b978a5fa02239fe))
* add support for translations of the user interface ([#42](https://github.com/mikedevnull/ferrisound/issues/42)) ([ed44359](https://github.com/mikedevnull/ferrisound/commit/ed443599091b469db7df13cc7384b3f6b329c66b))
* fetch artwork from Lyrion ([056516f](https://github.com/mikedevnull/ferrisound/commit/056516f91b52705f20b15fc3f23c4a89016e4563))
* find a playlist's artwork in Lyrion ([f45ffea](https://github.com/mikedevnull/ferrisound/commit/f45ffea5c22d79c6299d08155aae3a6b5cba929e)), refs [#24](https://github.com/mikedevnull/ferrisound/issues/24)
* let readers check their token with GET /api/v1/reader/me ([02d396c](https://github.com/mikedevnull/ferrisound/commit/02d396cf111a88c6f747ce2aa16af81e8e7bde44))
* preview Lyrion artwork before saving a card ([bfadca8](https://github.com/mikedevnull/ferrisound/commit/bfadca8e9a91b0f92cf1127752ff38b03a6f630a)), refs [#24](https://github.com/mikedevnull/ferrisound/issues/24)
* store card covers ([faee495](https://github.com/mikedevnull/ferrisound/commit/faee495d01989556ba221abf9d62af0269e915c6))
* use track artwork as the playlist cover ([f4ec9b2](https://github.com/mikedevnull/ferrisound/commit/f4ec9b28902b2d19e3830f30b728d2725f0c7c18)), refs [#24](https://github.com/mikedevnull/ferrisound/issues/24)

## 0.1.0 (2026-12-13)


### Features

* Add a livereloading middleware for actix-web ([#16](https://github.com/mikedevnull/ferrisound/issues/16)) ([368ba48](https://github.com/mikedevnull/ferrisound/commit/368ba4809c1328c6ff81f7a79515fc082e1aa9e7))
* Add API for readers ([#19](https://github.com/mikedevnull/ferrisound/issues/19)) ([a53c4dd](https://github.com/mikedevnull/ferrisound/commit/a53c4dde7bc124a592064b69bef7a032083a813d))
* control playback on Lyrion players ([6316a2f](https://github.com/mikedevnull/ferrisound/commit/6316a2fa49ae80ca851d28a60a49b2d218efbc8a))
* minimal card and tag management ([c35f99f](https://github.com/mikedevnull/ferrisound/commit/c35f99f1d20ae1e7f7c2709e7f7d8e74c8de0a43))
* play cards when their tags are put on readers ([f3a659a](https://github.com/mikedevnull/ferrisound/commit/f3a659a6dcb5ec614dd86a4506f2b408b08d3272))
* Support adding, removing and configuring readers ([1c9ec62](https://github.com/mikedevnull/ferrisound/commit/1c9ec62a0868a496f27cda25a855d2faf11150ec))
