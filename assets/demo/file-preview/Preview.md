# Release checklist

Review the package before publishing the next build.

## Verify the build

- Check the Linux, macOS, and Windows results.
- Open the demo workspace and confirm the terminal renders.
- Save the release notes with the artifacts.

> Keep the preview and release steps separate so the build can be reviewed first.

```sh
cargo fmt --check
cargo test
```
