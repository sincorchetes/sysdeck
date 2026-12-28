# The room where packaging/vmtest boots its machines: QEMU with KVM, what makes the seed of
# cloud-init, and ssh. Nothing of sysdeck is in the image: the packages, the checks and the cloud
# image of the distribution are mounted when it runs.
FROM debian:trixie-slim
RUN apt-get update \
    && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        qemu-system-x86 qemu-utils genisoimage openssh-client ca-certificates \
    && rm -rf /var/lib/apt/lists/*
