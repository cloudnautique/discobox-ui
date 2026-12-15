#!/usr/bin/env bash
# Runs "$@" in a nix-shell that provides the Linux dev packages CI installs with apt.
exec nix-shell -I nixpkgs=flake:nixpkgs -p pkg-config glib gtk3 webkitgtk_4_1 libxkbcommon dbus wayland libsoup_3 xorg.libX11 libGL libepoxy cairo pango gdk-pixbuf atk --run "$(printf '%q ' "$@")"
