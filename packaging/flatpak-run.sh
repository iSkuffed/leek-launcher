#!/bin/sh
# Installed as /app/bin/leek-launcher. Flatpak moves the XDG folders into
# ~/.var/app, but the game's scripts run on the host and read the host's, so
# the launcher has to use the same ones.
export XDG_CONFIG_HOME="${HOST_XDG_CONFIG_HOME:-$HOME/.config}"
export XDG_DATA_HOME="${HOST_XDG_DATA_HOME:-$HOME/.local/share}"
export XDG_STATE_HOME="${HOST_XDG_STATE_HOME:-$HOME/.local/state}"
exec /app/bin/leek-launcher-bin "$@"
