# Homelab

Homelab helps a user configure and inspect Raspberry Pi devices.
The user can reproduce a setup on a replacement device.

## Language

**Controller**:
The user's computer that runs Homelab and connects to a Pi.
_Avoid_: Hosted server, control plane

**Pi**:
A Raspberry Pi device that the user manages.
_Avoid_: Generic Linux host

**Profile**:
A named configuration that identifies a Pi and describes its desired setup.

**Desired configuration**:
The settings that the user wants Homelab to manage on a Pi.

**Observed state**:
The settings and health information that Homelab reads from a Pi.

**Adoption**:
The user's decision to accept existing Pi settings as the desired configuration.

**Change plan**:
The proposed steps that reconcile observed state with desired configuration.
_Avoid_: Deployment plan

**Operation**:
One attempt to apply a change plan to a Pi.

**Setup recipe**:
A portable description of desired settings that excludes credentials and device identity.
_Avoid_: Backup, disk image

**Device identity**:
The Tailscale credentials and state that identify one device within a Tailscale network.

**Subnet routing**:
Access to an advertised network through a Pi.

**Exit-node advertising**:
The Pi's offer to carry internet traffic for other Tailscale devices.
Advertising does not select an exit node on those devices.

**User lingering**:
A systemd setting that permits a user's services to run without an active login session.
