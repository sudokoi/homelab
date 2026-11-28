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

**Service domain**:
The parent DNS name for a profile's web services.
For example, `home.example.com` contains `media.home.example.com`.

**Service route**:
An explicit mapping from one service hostname to an upstream application.
_Avoid_: Subnet route

**Upstream application**:
The HTTP or HTTPS application that receives requests from the reverse proxy.

**Certificate credential**:
A DNS provider token that permits certificate validation and renewal.
It is separate from the credentials for SSH and Tailscale.

**Static response**:
An explicit service route that returns a configured text body and HTTP status.
It does not contact an upstream application.

**Upgrade plan**:
A change plan that selects exact service versions after checking available updates.
It is separate from ordinary configuration reconciliation.

**Health sample**:
A timestamped record of a Pi's health measurements and service checks.

**Health alert**:
A condition that requires attention, with a start time and a resolution time.
Repeated observations of the same condition belong to the same alert.

**Monitoring**:
Periodic read-only inspection that records health samples and evaluates health alerts.
