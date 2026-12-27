#!/bin/sh
set -eu
version=$(awk -F '"' '/^version = "/ {print $2; exit}' Cargo.toml)
test -s WhyLag.exe
makensis -NOCD "-DVERSION=$version" installer/WhyLag.nsi
sha256sum WhyLag.exe WhyLag-Setup.exe > SHA256SUMS.txt
