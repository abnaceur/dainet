#!/bin/bash
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
state=/var/lib/dainet-desktop-setup
mkdir -p "$state"
mountpoint=/run/dainet-install-media
mkdir -p "$mountpoint"
if ! mountpoint -q "$mountpoint"; then
    mount -o ro,nosuid,nodev,noexec /dev/disk/by-label/cidata "$mountpoint"
fi
cd "$mountpoint"
# The setup service owns the guest console until the desktop is installed.
if ! test -e "$state/installed"; then
    echo 'Preparing the DAInet desktop. Keep this window open while Debian downloads packages.'
    systemctl mask lightdm.service
    apt-get -o Acquire::Retries=3 update
    apt-get -o Acquire::Retries=3 install -y --no-install-recommends \
        xserver-xorg xserver-xorg-video-all xserver-xorg-input-libinput x11-xserver-utils \
        xfce4-session xfce4-panel xfdesktop4 xfwm4 xfce4-terminal thunar \
        lightdm lightdm-gtk-greeter policykit-1-gnome dbus-x11 firefox-esr ca-certificates gpgv
    python3 install.py './dainet_0.2.0~public40_amd64.deb' \
        --version '0.2.0~public40' --keyring "$PWD/development-release.gpg"
    touch "$state/installed"
fi
echo 'Choose a password for the local desktop account named dainet-owner.'
echo 'DAInet desktop packages ready; waiting for local console password.' > /dev/ttyS0
passwd dainet-owner
# A bookmark on the guest desktop lets the owner download the current public join file.
install -d -o dainet-owner -g dainet-owner -m 0755 /home/dainet-owner/Desktop
install -o dainet-owner -g dainet-owner -m 0644 /usr/share/applications/org.dainet.NodeManager.desktop /home/dainet-owner/Desktop/DAInet.desktop
cat > /home/dainet-owner/Desktop/Join-DAInet.html <<'HTML'
<!doctype html><html lang="en"><meta charset="utf-8"><title>Join DAInet</title><h1>Join DAInet</h1>
<p><a href="https://dainet.187-53-128-171.sslip.io/#join">Open the join guide and download the current network profile</a>.</p>
HTML
chown dainet-owner:dainet-owner /home/dainet-owner/Desktop/Join-DAInet.html
install -d /etc/lightdm/lightdm.conf.d
printf '[Seat:*]\nuser-session=xfce\ngreeter-hide-users=false\n' > /etc/lightdm/lightdm.conf.d/60-dainet.conf
systemctl unmask lightdm.service
systemctl enable lightdm.service
systemctl set-default graphical.target
echo 'DAInet guest is ready. Sign in as dainet-owner.' | tee /dev/ttyS0
systemctl start --no-block lightdm.service
touch "$state/complete"
systemctl disable dainet-guest-setup.service
