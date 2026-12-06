# Changelog

The notes below cover work since the latest tagged release. Use `git tag` to
find earlier releases and `git log older-tag..newer-tag` to compare them.

## Unreleased

### Added

- `WryDataStore` lets hosts choose the WKWebView data store before the first
  navigation.

### Changed

- Text styles resolve through `TextRole` and the active `Density` and `TextSize`.
  Hosts can change the text size through `AuiTheme::set_text_size`.
- The component, backend and protocol crates expose a smaller public API.
  The gallery owns its prototype data and internal examples. Use the rustdoc
  for the public API of the checkout you build against.

### Fixed

- The transcript's JSON formatter preserves raw values when indenting a
  complete document.
