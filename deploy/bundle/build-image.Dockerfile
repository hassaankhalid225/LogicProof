# Build image for the bundle's Rust binaries at the glibc 2.34 baseline (RHEL 9 family), used
# by `deploy/bundle/build-bundle.sh --build-image` (`just bundle-build-image`, then
# `just bundle image=logicproof-build:el9`). It holds only the C toolchain used as the linker;
# rustup, cargo, the toolchain and the dependency cache are mounted from the build host, and
# the build runs with `--network none`. Binaries linked here need glibc 2.34 or later
# (RHEL/Rocky/Alma 9: 2.34, Debian 12: 2.36, Ubuntu 22.04: 2.35, Ubuntu 24.04: 2.39).
FROM quay.io/rockylinux/rockylinux:9
RUN dnf -y install --setopt=install_weak_deps=False gcc && dnf clean all
