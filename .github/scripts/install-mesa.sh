#!/usr/bin/env bash
# Installs lavapipe (mesa-vulkan-drivers), the software Vulkan driver the parity tests and the
# snapshot scenes render on (src/ui/parity.rs).
#
# apt keeps the packages it fetches in $MESA_DEBS, which the workflow restores and saves with
# actions/cache, so a warm run installs without touching a mirror. A cold or stale cache downloads
# what's missing. Every apt call runs under `timeout`, and a failed install refreshes the package
# index and retries with backoff, so a stalled mirror costs minutes, not the whole job.
#
# Writes `debs=<count>` to $GITHUB_OUTPUT (when set): how many packages are in the cache folder.
set -uo pipefail

archives="${MESA_DEBS:-$HOME/mesa-debs}"
attempts="${MESA_ATTEMPTS:-3}"
install_timeout="${MESA_INSTALL_TIMEOUT:-100}"
update_timeout="${MESA_UPDATE_TIMEOUT:-90}"
sudo=()
[[ "$(id -u)" == 0 ]] || sudo=(sudo)

report() {
    local debs
    debs=$(find "$archives" -maxdepth 1 -name '*.deb' | wc -l)
    echo "mesa: $debs packages in $archives"
    [[ -n "${GITHUB_OUTPUT:-}" ]] && echo "debs=$debs" >> "$GITHUB_OUTPUT"
    return 0
}

installed() {
    dpkg-query -W -f='${Status}' mesa-vulkan-drivers 2>/dev/null | grep -qx 'install ok installed'
}

mkdir -p "$archives/partial"
if installed; then
    echo "mesa: mesa-vulkan-drivers is already installed"
    report
    exit 0
fi

net=(-o Acquire::Retries=2 -o Acquire::http::Timeout=20 -o Acquire::https::Timeout=20)
delay=5
for ((attempt = 1; attempt <= attempts; attempt++)); do
    # The cache folder is under the runner's home, which apt's _apt download user can't enter, so
    # download as root (apt falls back to that anyway, with a warning).
    if timeout "$install_timeout" "${sudo[@]}" apt-get "${net[@]}" -o "Dir::Cache::archives=$archives" \
        -o APT::Sandbox::User=root install -y mesa-vulkan-drivers; then
        # apt wrote the packages as root; the cache save step reads them as the runner user.
        "${sudo[@]}" chown -R "$(id -u):$(id -g)" "$archives"
        report
        exit 0
    fi
    if ((attempt == attempts)); then
        break
    fi
    echo "::warning::mesa-vulkan-drivers install attempt $attempt failed; refreshing the package index, then retrying in ${delay}s"
    timeout "$update_timeout" "${sudo[@]}" apt-get "${net[@]}" update || echo "mesa: apt-get update failed too"
    sleep "$delay"
    delay=$((delay * 3))
done
echo "::error::couldn't install mesa-vulkan-drivers after $attempts attempts"
exit 1
