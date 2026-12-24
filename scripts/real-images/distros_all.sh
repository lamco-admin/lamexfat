#!/bin/bash
H=$(dirname "$(readlink -f "$0")")
"$H/distro.sh" f_latest docker.io/library/fedora:latest 'dnf -y install exfatprogs'
"$H/distro.sh" f_raw quay.io/fedora/fedora:rawhide 'dnf -y install exfatprogs'
"$H/distro.sh" d_stable docker.io/library/debian:stable 'apt-get update && apt-get install -y exfatprogs'
"$H/distro.sh" d_unst docker.io/library/debian:unstable 'apt-get update && apt-get install -y exfatprogs'
"$H/distro.sh" u_devel docker.io/library/ubuntu:devel 'apt-get update && apt-get install -y exfatprogs'
"$H/distro.sh" tw docker.io/opensuse/tumbleweed 'zypper -n install exfatprogs'
"$H/distro.sh" arch docker.io/library/archlinux:latest 'pacman -Sy --noconfirm exfatprogs'
"$H/distro.sh" alpine docker.io/library/alpine:edge 'apk add exfatprogs'
"$H/distro.sh" r9 docker.io/library/rockylinux:9 'dnf -y install epel-release && dnf -y install exfatprogs'
"$H/distro.sh" r10 docker.io/rockylinux/rockylinux:10 'dnf -y install epel-release && dnf -y install exfatprogs'
