# rosfix (Dev Container Feature)

Installs [rosfix](https://github.com/SohamWalam11/ros2-safety-lint), the static checker for
silent ROS 2 misconfigurations, into a dev container.

```json
"features": {
    "ghcr.io/sohamwalam11/ros2-safety-lint/rosfix:1": {}
}
```

| Option | Default | Description |
|---|---|---|
| `version` | `latest` | Release tag to install, for example `v0.2.4`, or `latest` |

The Feature downloads the Linux release binary for the container's architecture (x86_64 or
aarch64) and checks it against the release's `SHA256SUMS` before installing it to
`/usr/local/bin/rosfix`. It needs a glibc-based image, such as the `ros` images or the
Debian and Ubuntu dev container images; on other systems, use `cargo install rosfix`.
