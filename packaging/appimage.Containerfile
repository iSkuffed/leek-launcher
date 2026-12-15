# Ubuntu 22.04: the AppImage then runs wherever glibc is 2.35 or newer.
FROM docker.io/library/ubuntu:22.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    build-essential ca-certificates curl libasound2-dev libudev-dev pkg-config squashfs-tools
ENV RUSTUP_HOME=/opt/rustup PATH=/opt/cargo/bin:$PATH
RUN curl -sSf https://sh.rustup.rs | CARGO_HOME=/opt/cargo sh -s -- -y --profile minimal --default-toolchain 1.97.1
# the small program at the front of an AppImage, which mounts the rest
RUN curl -sSfL -o /opt/runtime \
    https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
    && echo '2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d  /opt/runtime' | sha256sum -c
# builds the .deb and .rpm (build-deb-rpm.sh): one tool for both formats
RUN curl -sSfL -o /opt/nfpm.tar.gz \
    https://github.com/goreleaser/nfpm/releases/download/v2.49.2/nfpm_2.49.2_Linux_x86_64.tar.gz \
    && echo '494554fc9105c0bcea5c5e8e6cb9b4ac155ff5b22f27501c9e9e8d8803ca1c15  /opt/nfpm.tar.gz' | sha256sum -c \
    && tar -xzf /opt/nfpm.tar.gz -C /usr/local/bin nfpm && rm /opt/nfpm.tar.gz
