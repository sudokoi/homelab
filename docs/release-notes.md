Homelab runs on the controller and manages Raspberry Pi OS Lite (Debian 13, ARM64)
through SSH. Each archive includes the executable, MIT license, and example profile.

**Preview:** Fresh-Pi provisioning, boot recovery, and unattended certificate renewal
have not yet been verified on dedicated hardware. See the repository's verification
record before using provisioning on an existing setup.

Controller targets: macOS 15 or later and Linux with glibc 2.39 or later, on ARM64
or x86-64. The browser dashboard is bundled in the executable.

Check the archive against `SHA256SUMS`, extract it, then run `homelab --help`.
The executable is not code-signed or notarized.
