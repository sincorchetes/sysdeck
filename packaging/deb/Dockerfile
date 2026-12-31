# What make-deb.sh needs to build, on the Debian or Ubuntu given as BASE (see docker-deb.sh).
ARG BASE=debian:bookworm
FROM ${BASE}

RUN apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        build-essential ca-certificates clang curl dpkg-dev libclang-dev linux-libc-dev libpam0g-dev pkg-config \
        libseat-dev libinput-dev libxkbcommon-dev

# The distribution's rustc is too old.
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --profile minimal --default-toolchain stable
