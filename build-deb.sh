#!/bin/sh
# Builds only the .deb. packaging/linux.sh makes all the Linux formats.
exec bash "$(dirname "$0")/packaging/linux.sh" deb
