# AnsiBox

**Build an Ansible lab on Windows with one command.**

![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)
![PowerShell 5.1+](https://img.shields.io/badge/PowerShell-5.1%2B-blue.svg)
![Platform: Windows + Hyper-V](https://img.shields.io/badge/platform-Windows%20%2B%20Hyper--V-0078D4.svg)

AnsiBox creates a **control node** with Ansible preinstalled and **worker nodes** on Hyper-V. Choose Debian 13 or AlmaLinux 9, then manage the lab from the [Windows dashboard](#windows-dashboard) or the [PowerShell CLI](#quick-start).

**[Download v2.1.0 for Windows x64](https://github.com/sicksociety/ansibox/releases/tag/v2.1.0)** · [Code signing policy](CODE_SIGNING.md) · [Privacy policy](PRIVACY.md)

This release is **unsigned**. Review the [download instructions](#launch-from-a-release) before running it. Creating a lab changes Hyper-V networking, downloads OS images and packages, and may install QEMU through WinGet.

![AnsiBox dashboard showing the controller and two workers running, with IP addresses, CPU, RAM and available shortcuts](docs/images/dashboard.png)

```powershell
.\ansibox.ps1 start
.\ansibox.ps1 ssh
# then, on the control node:
cd ~/lab && ansible all -m ping
```

## Contents

- [Windows dashboard](#windows-dashboard)
- [Why AnsiBox](#why-ansibox)
- [How it works](#how-it-works)
- [Requirements](#requirements)
- [Quick start](#quick-start)
  - [Windows PowerShell 5.1 execution policy](#windows-powershell-51-execution-policy)
- [Commands](#commands)
- [Flags](#flags)
- [Choosing an OS](#choosing-an-os)
- [Networking](#networking)
- [What gets built](#what-gets-built)
- [Where files live](#where-files-live)
- [Permissions](#permissions)
- [Built-in prerequisite checks](#built-in-prerequisite-checks)
- [Troubleshooting](#troubleshooting)
- [Cleaning up](#cleaning-up)
- [Security notes](#security-notes)
- [Building and signing](#building-and-signing)
- [Feedback](#feedback)
- [License](#license)

## Windows dashboard

Run `.\ansibox.exe` without arguments in Windows Terminal. You can [build it locally](#building-and-signing) or [download a release](#launch-from-a-release). The Rust/Ratatui dashboard includes the PowerShell engine and shares profiles, disks and flags with the standalone script.

For your first lab, open PowerShell as Administrator, press **N**, choose a template with **←** or **→**, then press **Enter**. The dashboard shows one progress bar during setup. Press **L** to inspect the output while it runs.

![Debian image downloading at 94 percent with a single progress bar and the Logs shortcut](docs/images/download.png)

<details>
<summary>Keyboard help, confirmation and compact layout</summary>

Press **?** to see all shortcuts. Press **?** again or **Esc** to close help.

![Keyboard shortcuts grouped by lab, node, tools, destructive actions and log navigation](docs/images/keyboard-help.png)

Deleting a lab or restoring the baseline requires **Y**. Press **Enter**, **N** or **Esc** to cancel.

![Delete confirmation for the lab and its three VMs, with No as the default](docs/images/confirm-delete.png)

The dashboard needs at least **60 × 16** terminal cells. As the window narrows, CPU and RAM disappear first, then IP.

![Compact dashboard at 60 by 16 with the three VM names and their states](docs/images/compact.png)

</details>

<details>
<summary>NAT conflicts, SSH timeouts and the Logs view</summary>

If another NAT covers a different subnet, review [sharing WinNAT](#sharing-winnat-across-two-internal-switches) before resuming setup with **S**.

![Provisioning paused because vm-wsl-nat needs to cover both subnets](docs/images/nat-conflict.png)

A running VM may still be booting. If SSH times out, wait about 30 seconds and press **I** to retry Ansible ping.

![SSH timeout with a prompt to wait for the VMs to boot and retry](docs/images/ssh-timeout.png)

Press **L** for the last 1,000 log entries. Repeated progress updates collapse into one entry. Scroll with **↑** and **↓**, page with **PgUp** and **PgDn**, or jump to the top or bottom with **g** or **G**. Press **Esc** to return.

![Logs showing network checks, image conversion and a failed Ansible ping with the underlying SSH timeout](docs/images/logs.png)

</details>

### Keyboard shortcuts

| Key | Action |
| --- | --- |
| P | Enter a profile name. The default is `lab`. |
| N | Choose a template with Left or Right, then press Enter to create the lab. |
| S / X | Start or resume the lab / stop the lab. |
| R / D | Refresh VM status / run diagnostics. |
| Up, Down, Enter | Select a VM and open SSH. Exit SSH to return. |
| A / Z / B | Start, stop or restart the selected VM. |
| I / L | Run Ansible ping / open Logs. |
| K / U | Create the `baseline` checkpoint on every VM / restore it after confirmation. |
| Delete | Delete the current lab after confirmation. |
| ? | Show or hide all shortcuts. |
| Esc / Q | Back / quit when idle. |

The dashboard checks [permissions](#permissions) at startup. Administrators and members of **Hyper-V Administrators** see the VM list automatically. A banner explains missing access and dimmed shortcuts are disabled. **D** still runs Doctor and can prompt for elevation. To create or delete a lab, or resume interrupted setup, launch the dashboard as Administrator.

When Windows prompts for elevation, the worker uses the original lab directory, profile and arguments. The administrator must have access to that directory. The executable runs its embedded script with process-scoped `RemoteSigned`. Managed Windows policies take precedence.

### Launch from a release

1. Download `ansibox.exe` and `SHA256SUMS` from [v2.1.0](https://github.com/sicksociety/ansibox/releases/tag/v2.1.0) into the same directory. The other scripts are optional.
2. [Check the executable's SHA-256 digest](CODE_SIGNING.md#verify-a-download). A match confirms consistency with the published checksums. It cannot authenticate the publisher.
3. The published v2.1.0 executable requires the [Microsoft Visual C++ v14 Redistributable for x64](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170). If Windows reports a missing `VCRUNTIME140.dll`, install the x64 package from Microsoft or use the [standalone PowerShell script](#quick-start).
4. If you trust the source and your organization allows unsigned software, open PowerShell in the download directory and run the command below. Windows may display an unknown publisher warning or block the file.

```powershell
.\ansibox.exe
```

**One-command launcher availability.** The remote launcher requires a trusted signature and is unavailable for v2.1.0. The repository copy of `run.ps1` is a packaging template. Only signed releases provide a launcher with the version, executable hash and publisher thumbprint filled in.

## Why AnsiBox

Learning Ansible needs a few Linux machines you can break and rebuild freely. Setting them up by hand (installing an OS, fixing IPs, copying SSH keys, installing Ansible) takes longer than the learning itself. AnsiBox does all of that for you, so you go from nothing to a working lab with one command, and back to nothing with another.

- **One command to a working lab.** `start` downloads the image, builds the network, creates the VMs, waits for SSH and configures the control node.
- **Two operating systems.** Debian 13 (apt) or AlmaLinux 9 (dnf, SELinux), so you can practice on both Linux families.
- **Tiny disk footprint.** Every VM is a Hyper-V differencing disk on one shared, read-only base image, so extra nodes cost almost no disk space.
- **Fixed IPs.** Static addressing via cloud-init network-config, so your inventory never changes between restarts.
- **Internal networking.** AnsiBox creates a Hyper-V switch and reuses a compatible NAT or creates one if none exists.
- **Ready-to-use Ansible.** The control node gets an inventory, an `ansible.cfg`, an SSH key and a smoke-test playbook.
- **Verified download.** The base image is checked against the distribution's published checksums.
- **minikube-style CLI.** `--nodes 3` and `--nodes=3` both work; `up` and `destroy` still work as aliases for `start` and `delete`.

## How it works

The dashboard and CLI share a PowerShell engine that manages Hyper-V on your PC. It creates a private network, boots a few VMs from a cloud image, and gives the first one everything it needs to manage the others.

```
 Your Windows PC (Hyper-V)
 |
 |  ansibox.ps1 creates an internal switch + NAT  (172.16.10.0/24)
 |        172.16.10.1  = your PC (the gateway)
 |
 +-- lab-control  172.16.10.2   Ansible + SSH key + ~/lab (inventory, ansible.cfg, site.yml)
 +-- lab-node1    172.16.10.3   managed over SSH
 +-- lab-node2    172.16.10.4   managed over SSH
```

Each piece exists for a reason:

| Piece                                 | Why it exists                                                                                         |
| ------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| Official cloud image (qcow2)          | A small, ready-made OS built for automation. No installer to click through.                           |
| Shared base disk + differencing disks | Convert the image once; every VM is a thin layer on top. Fast to create, almost no extra disk space.  |
| cloud-init seed ISO                   | Configures each VM on first boot (user, SSH key, hostname, static IP, packages) with no manual steps. |
| Internal switch + NAT                 | Gives the VMs internet access without touching your real network or exposing them to your LAN.        |
| Fixed IPs and MAC addresses           | Your Ansible inventory stays valid after every stop, start or reboot.                                 |
| Lab SSH key                           | Key-only login, so Ansible connects to every node without passwords.                                  |
| `~/lab` on the control node           | A working starting point: inventory, config and a first playbook you can edit and rerun.              |

## Requirements

| Requirement             | Notes                                                                                                                                                               |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Windows with Hyper-V    | Pro, Enterprise or Education. Enable with `Enable-WindowsOptionalFeature -Online -FeatureName Microsoft-Hyper-V-All`, then reboot.                                  |
| Published v2.1.0 executable | [Visual C++ v14 Redistributable (x64)](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170). The standalone PowerShell script does not require it. |
| PowerShell 5.1 or newer | Interactive sessions request UAC when required. For unattended provisioning, run elevated.                  |
| NetNat cmdlets          | `New-NetNat` must be available (needed for the lab's internet access).                                                                                              |
| Windows OpenSSH Client  | `ssh`, `scp` and `ssh-keygen` (Settings > Optional features).                                                                                                       |
| `curl.exe`              | Ships with current Windows 10/11.                                                                                                                                   |
| `qemu-img`              | Used once per OS to convert the qcow2 image to VHDX. If missing, AnsiBox tries to install QEMU via `winget`; otherwise get it from <https://qemu.weilnetz.de/w64/>. |
| Internet access         | For the one-time image download (a few hundred MB; about 560 MB for AlmaLinux) and for package installs inside the VMs.                                             |

## Quick start

Open **Windows PowerShell** (`powershell.exe`) and change to the AnsiBox folder. In Windows PowerShell 5.1, this command shows version `5.1` and edition `Desktop`.

```powershell
$PSVersionTable | Select-Object PSVersion, PSEdition
```

Run AnsiBox from that folder.

```powershell
.\ansibox.ps1 start                 # asks for the OS, then builds control + 2 workers (3 nodes)
.\ansibox.ps1 status                # see names, state, OS, IPs
.\ansibox.ps1 ssh                   # shell on the control node
```

On the control node:

```bash
cd ~/lab
ansible all -m ping
ansible-playbook site.yml           # installs a small package on the workers and says hello
```

### Windows PowerShell 5.1 execution policy

If you see `ansibox.ps1 cannot be loaded because running scripts is disabled on this system`, PowerShell blocked the script before AnsiBox started. On a personal PC, run the following in the same PowerShell window. The setting expires when you close the window.

```powershell
Set-ExecutionPolicy -Scope Process -ExecutionPolicy RemoteSigned
.\ansibox.ps1 start
```

If the script is still blocked, run `Get-ExecutionPolicy -List` and check the result.

- If `MachinePolicy` or `UserPolicy` is set, it takes precedence over `Process`. Contact the administrator who manages the policy.
- If the effective policy is `RemoteSigned` and PowerShell says the script is unsigned, verify that you trust the downloaded copy. Then run `Unblock-File -LiteralPath .\ansibox.ps1` and retry `.\ansibox.ps1 start`.

[Microsoft documentation on execution policies](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_execution_policies?view=powershell-5.1)

### How long does the first start take?

The first `start` is dominated by the image download, so it depends mostly on your internet speed (then conversion, first boot and package installs). As a reference point, a full first run took about **8 minutes on a 30 Mbit/s connection**. The dashboard shows a percentage when the mirror provides the image size and downloaded MiB otherwise. AnsiBox retries transient failures up to twice. Repeating `start` resumes a partial image when the mirror supports range requests. AnsiBox checks the distribution checksum before converting the image. The image is cached afterwards, so later starts are much faster.

## Commands

| Command  | What it does                                                                       |
| -------- | ---------------------------------------------------------------------------------- |
| `start`  | Creates the lab, retries interrupted provisioning, or powers existing VMs back on. |
| `stop`   | Gracefully shuts down all running lab VMs. Disks and data are kept.                |
| `status` | Shows each VM's name, state, OS, IP, CPU count and memory.                         |
| `ssh`    | Connects to a node over SSH (default: `control`).                                  |
| `delete` | Removes the lab's VMs, disks, switch and dedicated NAT. Keeps shared NATs. |
| `help`   | Prints usage (also `-h` / `--help`). `help <command>` shows one command in detail. |

`start` and `delete` print the total time they took.

### Dashboard commands and automation

```powershell
.\ansibox.exe doctor
.\ansibox.exe start --template small --profile study
.\ansibox.exe status --profile study --json
.\ansibox.exe ping --profile study
.\ansibox.exe restart --profile study --node node1
.\ansibox.exe snapshot --profile study --name before-role
.\ansibox.exe restore --profile study --name before-role
.\ansibox.exe --version
```

- `small` provisions two Debian VMs with one CPU and 1 GB each. `standard` provisions three Debian VMs with two CPUs and 1 GB each. `enterprise` provisions four AlmaLinux VMs with two CPUs and 2 GB each. Explicit flags override template defaults.
- `doctor` requests elevation when needed to check Hyper-V access, tools, networking and host capacity. Use `doctor --no-elevate` to diagnose the current account. Provisioning checks available RAM and disk space before creating VMs.
- `start`, `stop` and `restart` accept `--node control` or `--node node1` for an existing VM. Restart uses a guest shutdown followed by power-on.
- `snapshot` and `restore` default to `baseline`. Restore discards later VM changes and asks for confirmation. Use `--force` for unattended restore. AnsiBox checks all VMs before proceeding, then processes them sequentially. If Hyper-V fails partway through, inspect the completed VMs before retrying. Checkpoints cover VM state only. Host files and network settings are separate.
- `status --json` returns one object with `profile`, `subnet`, `pending` and `nodes`. Use `--events` for newline-delimited JSON on stdout during provisioning or management. Each event has a `type`, a `message` and optional `data`. Errors return exit code 1.
- `--no-elevate` disables UAC prompts. CI, redirected input and structured output suppress automatic prompts. The dashboard passes `--uac` for background commands and skips the initial status check when the account lacks Hyper-V access.

### `start`

```powershell
.\ansibox.ps1 start
.\ansibox.ps1 start --distro rhel
.\ansibox.ps1 start --nodes 4 --memory 2g
.\ansibox.ps1 start --cpus 4 --disk-size 20g
.\ansibox.ps1 start --subnet 10.77.5.0/24
.\ansibox.ps1 start --memory-mode dynamic
```

`start` behaves like minikube's:

- **Pending build** -> retries provisioning with the saved settings and keeps existing VMs and disks.
- **No lab yet** -> builds everything.
- **Lab exists, no `--nodes` flag** -> just powers the VMs on (and recreates the switch/NAT if the host lost them, e.g. after a reboot). Files in `~/lab` on the control node are left alone.
- **Lab exists, `--nodes` passed** -> re-runs the build: existing VMs are kept and missing nodes are added (nodes are never removed). If you edited `inventory.ini`, `ansible.cfg` or `site.yml` in `~/lab`, **your files are kept**; when AnsiBox's generated version differs, it is saved next to yours as `<name>.new`.

When `start` is about to create a new lab, it asks which OS to use (see [Choosing an OS](#choosing-an-os)). When creating VMs without a saved memory preference, it also asks whether they should use **static** memory (fixed RAM, the default) or **dynamic** memory. Press Enter for the default, or pass `--distro` / `--memory-mode` to skip the questions. Both questions are skipped when there is no console to answer them (for example in CI), and the defaults are used. Neither is asked when `start` retries provisioning or powers on an existing lab.

During provisioning, `start` waits for SSH and cloud-init, checks Python on the workers and Ansible on the control node, and installs the lab files. It reports cloud-init warnings by node. If a required step fails, `start` exits with code 1 and reports where to look.

After addressing the problem, run `start` again in an Administrator PowerShell with the same profile and `LAB_HOME`. The retry uses the saved settings. Use `delete` for that profile if you want to discard the pending build and choose different settings.

```powershell
.\ansibox.ps1 start --profile demo --distro rhel --nodes 4 --memory 2g
# After fixing a failure, retry the same build:
.\ansibox.ps1 start --profile demo
```

### `ssh`

```powershell
.\ansibox.ps1 ssh                   # control node
.\ansibox.ps1 ssh -n node1          # a worker
.\ansibox.ps1 ssh node2             # positional also works
```

`ssh` needs no Administrator rights: a node's IP address is fixed by its name.

### `delete`

```powershell
.\ansibox.ps1 delete                # asks for confirmation
.\ansibox.ps1 delete --force        # no prompt
.\ansibox.ps1 delete --purge        # also wipes the lab folder (keys + cached images)
```

Only VMs named `<profile>-control` and `<profile>-node<N>` are removed; other VMs are left alone.

## Flags

| Flag              | Default           | Range               | Description                                                                  |
| ----------------- | ----------------- | ------------------- | ---------------------------------------------------------------------------- |
| `--nodes`         | `3`               | 2-11                | Total node count, **control included** (3 = control + 2 workers).            |
| `--distro`        | `debian` (asked)  | `debian`, `rhel`    | Operating system of the lab. See [Choosing an OS](#choosing-an-os).          |
| `--cpus`          | `2`               | 1-8                 | vCPUs per VM.                                                                |
| `--memory`        | `1024`            | 512-16384 MB        | RAM per VM.                                                                  |
| `--memory-mode`   | `static` (asked)  | `static`, `dynamic` | Fixed RAM per VM, or let Hyper-V resize it. See [Memory mode](#memory-mode). |
| `--disk-size`     | `10g`             | 4-200 GB            | Virtual disk size per VM.                                                    |
| `--subnet`        | `172.16.10.0/24`  | any /24             | Lab network.                                                                 |
| `--dns`           | `1.1.1.1,8.8.8.8` | -                   | DNS servers handed to the VMs (comma or space separated).                    |
| `-p`, `--profile` | `lab`             | letters/digits      | Lab name; prefixes every VM and the switch/NAT.                              |
| `-n`              | -                 | -                   | `--nodes` for `start`, `--node` for `ssh` (as in minikube).                  |
| `-f`, `--force`   | off               | -                   | Skip the confirmation prompt on `delete`.                                    |
| `--purge`         | off               | -                   | With `delete`, also remove the lab folder.                                   |
| `-h`, `--help`    | -                 | -                   | Show usage.                                                                  |

Flags accept `--flag value`, `--flag=value`, and the short forms above.

### Choosing an OS

AnsiBox supports two operating systems, so you can practice on both Linux families:

| `--distro`                                     | OS                           | Package manager | Image                                   |
| ---------------------------------------------- | ---------------------------- | --------------- | --------------------------------------- |
| `debian` (default; aliases `deb`, `d`)         | Debian 13 "Trixie"           | `apt`           | Official `genericcloud` image           |
| `rhel` (aliases `redhat`, `almalinux`, `alma`) | AlmaLinux 9 (Red Hat family) | `dnf`, SELinux  | Official `GenericCloud` image (~560 MB) |

AlmaLinux is a free, binary-compatible rebuild of RHEL: no subscription and no license, and the same tooling as RHEL, Rocky and CentOS Stream.

- If you don't pass `--distro`, `start` asks **once**, when it creates a new lab.
- A lab uses **one OS until you `delete` it**. The choice is remembered for that lab, and `status` shows it.
- Each OS has its own cached image, so switching later only downloads the image you haven't used yet.
- AlmaLinux needs about 1024 MB per VM to install packages reliably; AnsiBox warns you if you ask for less.
- On both OSes the control node ends up with the same Ansible collections (`ansible.posix`, `community.general`), so the same playbooks work on either lab.

### Size format

Sizes follow minikube: `<number>[b|k|m|g]` with an optional trailing `b`. A bare number is **megabytes**, so `2048`, `2048mb` and `2g` are all the same.

> PowerShell converts an unquoted `2gb` or `512mb` into a byte count before the script sees it. AnsiBox detects such large bare numbers and treats them as bytes, so all of these work.

### Memory mode

- **static** (default): every VM gets exactly `--memory` MB.
- **dynamic**: each VM starts at `--memory` MB, and Hyper-V may shrink it to 512 MB or grow it up to twice `--memory` (at most 16384 MB).

Press Enter for static memory on first creation. Additional VMs inherit the saved preference unless you supply `--memory-mode`.

Dynamic memory only grows if the guest supports Hyper-V memory ballooning. Inside a VM, `lsmod | grep hv_balloon` shows whether the driver is loaded. If a VM never gets more memory, use static. You can check what a VM uses with `Get-VMMemory -VMName lab-control`.

### Notes on what applies when

- `--cpus`, `--memory` and `--memory-mode` apply to VMs **as they are created**. Existing VMs keep their settings.
- `--disk-size` is applied **once per OS**, when that OS's shared base disk is built. To change it later, use `delete --purge` and start again.

## Networking

AnsiBox creates an **internal** Hyper-V switch named `<profile>-net` (default `lab-net`). It reuses an active WinNAT prefix that contains the lab's entire /24, or creates `<profile>-nat` if there is no NAT. Addresses are fixed:

| Address       | Role                                                |
| ------------- | --------------------------------------------------- |
| `172.16.10.1` | Host / gateway (the `vEthernet` adapter on your PC) |
| `172.16.10.2` | `lab-control`                                       |
| `172.16.10.3` | `lab-node1`                                         |
| `172.16.10.4` | `lab-node2`                                         |
| ...           | `lab-nodeN` -> `172.16.10.(2+N)`                    |

Each VM gets a static MAC (`00:15:5D:10:0A:xx`) so cloud-init can match the right NIC and apply the static config. There is no DHCP on the lab network.

### Sharing WinNAT across two internal switches

Windows supports one WinNAT prefix per host. A wider prefix can cover separate /24 networks. For example, `172.16.0.0/19` includes both `172.16.10.0/24` and `172.16.20.0/24`. Each switch keeps its own gateway, subnet mask and guest addresses. Traffic between switches depends on host routing and firewall rules. [Microsoft WinNAT guidance](https://learn.microsoft.com/en-us/windows-server/virtualization/hyper-v/setup-nat-network)

To expand an existing /24, run the migration in Administrator PowerShell. Substitute the name shown by `Get-NetNat`. The first command previews the change. The second prompts for confirmation because replacing the NAT interrupts active connections.

```powershell
.\scripts\Expand-LabNat.ps1 -Name vm-wsl-nat -LabSubnet 172.16.10.0/24 -WhatIf
.\scripts\Expand-LabNat.ps1 -Name vm-wsl-nat -LabSubnet 172.16.10.0/24
.\ansibox.ps1 start --profile lab
```

The migration chooses the smallest common prefix for two private /24s within a /16. It checks for conflicting routes, static mappings and custom routing settings. It saves the original NAT configuration under `%ProgramData%` and attempts to restore it if replacement fails. Repeating the command when the lab is already covered leaves the NAT in place. The release package includes `Expand-LabNat.ps1` beside the executable.

- Both `doctor` and `start` check NAT compatibility. A conflicting prefix stops provisioning before the image download. The dashboard uses the expanded NAT automatically on retry. Deleting a lab retains the shared NAT.
- If the chosen subnet is already in use by another interface on your PC, AnsiBox refuses to continue. Pick another with `--subnet`.

## What gets built

**Every VM**

- Generation 2 Hyper-V VM, Secure Boot off, differencing disk on the shared base image
- Static memory by default, or dynamic memory if you chose it (see [Memory mode](#memory-mode))
- User `ansible` with passwordless `sudo` and key-only SSH (password login locked)
- Hyper-V guest services installed and enabled (`hv-kvp-daemon` on Debian, `hypervkvpd` on AlmaLinux), so Hyper-V can see the VM's IP address
- Configured on first boot through a cloud-init NoCloud seed ISO (built with the IMAPI2 COM API that ships with Windows, so no extra ISO tools are needed)

**Control node (`lab-control`)**

- Ansible installed from the OS packages (`ansible` on Debian, `ansible-core` plus the `ansible.posix` and `community.general` collections on AlmaLinux)
- The lab's private key copied to `~/.ssh/id_ed25519`
- `~/lab/` containing:
  - `inventory.ini` - `[control]` (local connection) and `[nodes]` groups
  - `ansible.cfg` - points at the inventory, disables host key checking
  - `site.yml` - a smoke-test playbook that installs a small package on the workers (`htop` on Debian, `tmux` on AlmaLinux) and prints a hello message

## Where files live

Lab data is stored in `%USERPROFILE%\ansible-lab` by default. Set the `LAB_HOME` environment variable to put it somewhere else (like `MINIKUBE_HOME`).

```
ansible-lab\
  images\       cached OS images (qcow2) + the converted base VHDX of each OS
  vms\          one folder per VM (differencing disk, seed ISO)
  lab.distro    which OS this lab was built with (removed by delete)
  lab.profile.json  completed build settings, including subnet and memory mode
  lab.pending.json  settings for an interrupted build (removed on success or delete)
  lab_key       private SSH key for the lab (lab_key.pub = public key)
  known_hosts
```

Connect without the helper:

```powershell
ssh -i "$env:USERPROFILE\ansible-lab\lab_key" ansible@172.16.10.2
```

`LAB_HOME` must be a plain NTFS folder (not compressed or encrypted); Hyper-V can't attach such VHDX files.

## Permissions

After a successful build the profile stores the OS, VM defaults, subnet and DNS. Reuse `--profile` for status, SSH and expansion. Older labs still use the original defaults and distro marker. For an older lab on a custom subnet, supply that subnet explicitly until a successful build saves it. Deleting a lab clears its profile.

AnsiBox checks permissions for each operation.

| Command                                                     | Needs                                                                  |
| ----------------------------------------------------------- | ---------------------------------------------------------------------- |
| `help`, `ssh`                                               | Nothing special.                                                       |
| `status`, `stop`, `start` (resume)                          | Administrator **or** membership of the `Hyper-V Administrators` group. |
| `start` (new lab, `--nodes`, or repairing the host network) | Administrator: it creates the virtual switch, NAT and host IP address. |
| `delete`                                                    | Administrator to remove the virtual switch and any dedicated NAT. |

To use `status`, `stop`, `start` and `ssh` day to day without elevation, run this once in an elevated PowerShell, then sign out and back in:

```powershell
Add-LocalGroupMember -Group (Get-LocalGroup -SID S-1-5-32-578) -Member $env:USERNAME
```

## Built-in prerequisite checks

AnsiBox checks the prerequisites for each command and gives a short error with the next steps. If Windows PowerShell blocks the script before it starts, see [Windows PowerShell 5.1 execution policy](#windows-powershell-51-execution-policy).

On a healthy machine these checks take about a second or two. The slower Windows feature query (is Hyper-V installed, is a restart pending, is this Windows Home) only runs when one of the quick checks fails, to explain why.

| Check                                                              | If it fails                                                                                                   |
| ------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------- |
| Running as **Administrator** (where required)                      | Requests elevation interactively or prints instructions when prompts are disabled.                                       |
| **Hyper-V is enabled** (and the Windows edition supports it)       | Gives the exact `Enable-WindowsOptionalFeature` command, or says plainly that Windows Home can't run Hyper-V. |
| **Restart pending** after enabling Hyper-V                         | Tells you to reboot.                                                                                          |
| **Hypervisor is actually running**                                 | Points to a reboot, the `hypervisorlaunchtype` boot setting and BIOS/UEFI virtualization.                     |
| **Hyper-V Virtual Machine Management service (`vmms`)** is running | Starts it automatically if it is stopped; if that fails, gives manual steps.                                  |
| **Hyper-V PowerShell module** and a working connection to Hyper-V  | Gives the command to install the module or points at permissions.                                             |
| `start` only: **NetNat, OpenSSH client, `curl.exe`**               | Lists exactly which tools are missing and how to install them.                                                |

Example:

```
X AnsiBox must be run as Administrator (creating VMs, virtual switches and NAT requires it).

  How to fix:
    1. Close this window and open PowerShell as Administrator: right-click Start, then choose "Terminal (Admin)" or "Windows PowerShell (Admin)".
    2. Go back to this folder and re-run:  .\ansibox.ps1 start
```

`help` works without Administrator rights or Hyper-V, so you can read the usage anywhere.

## Troubleshooting

| Symptom                                                   | What to do                                                                                                                                                  |
| --------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Hyper-V is not enabled on this PC`                       | Run `Enable-WindowsOptionalFeature -Online -FeatureName Microsoft-Hyper-V-All -All`, reboot, and re-run.                                                    |
| `Hyper-V is installed, but the hypervisor is not running` | Reboot; then check `bcdedit /enum` for `hypervisorlaunchtype Auto` and that virtualization is on in BIOS/UEFI.                                              |
| `Another NAT already exists`                              | Check `Get-NetNat` and review [sharing WinNAT](#sharing-winnat-across-two-internal-switches). |
| `Subnet ... is already in use`                            | Choose a different `--subnet`.                                                                                                                              |
| `Timed out waiting for SSH`                               | First boot can take 1-3 minutes (more on slow disks or networks). Check the VM console in Hyper-V Manager, and confirm the host adapter has the gateway IP. |
| `checking for ansible failed` or `checking for python3 failed` | Check `sudo cloud-init status --long` on the named VM. After fixing the guest, rerun `start` for the same profile. |
| `is still sparse/compressed/encrypted`                    | Set `LAB_HOME` to a plain NTFS folder and retry.                                                                                                            |
| `Checksum mismatch`                                       | The corrupt download is removed automatically; just re-run.                                                                                                 |
| The first `start` is very slow                            | Almost always the image download. It depends on your connection and is only done once per OS.                                                               |
| VM exists but is on the wrong switch                    | Check the VM network adapter in Hyper-V Manager, then retry `start`. |
| Host key warnings after rebuilding a VM                   | AnsiBox clears stale host keys for lab IPs automatically before connecting.                                                                                 |
| Want a different OS in an existing lab                    | A lab keeps one OS. Run `delete`, then `start --distro <os>`.                                                                                               |

## Cleaning up

Use `.\ansibox.exe delete` or the standalone script for each profile you want to remove. Add `--profile <name>` for named labs. **Use `--purge` only for the last lab**, after checking the data directory. It deletes the entire directory, including any unrelated files and data shared with other profiles.

```powershell
.\ansibox.ps1 delete --force            # remove the lab and keep cached images and keys
.\ansibox.ps1 delete --purge            # confirm removal of the entire lab data directory
```

Both commands preserve shared NATs. To uninstall, close AnsiBox and remove the downloaded files. If present, remove the launcher cache under `%LOCALAPPDATA%\AnsiBox`. Review any NAT backups in `%ProgramData%` before removing them. If you no longer need QEMU, uninstall it through Windows Settings.

## Security notes

- The lab SSH key has **no passphrase** and is meant for throwaway lab VMs only. Don't reuse it elsewhere.
- VMs sit behind NAT on an internal switch and are not reachable from your LAN.
- Secure Boot is disabled on the VMs so the cloud image boots reliably.

## Building and signing

On Windows x64 with Rust, the Visual Studio C++ build tools and the Windows SDK, run these from the repository root. For a custom SDK location, set `RC` to the path to `rc.exe`.

```powershell
cargo test --locked
cargo build --release --locked
.\tests\provisioning.ps1
.\tests\network.ps1
.\tests\launcher.ps1
```

After `cargo build --release --locked`, run `.\target\release\ansibox.exe` to open the dashboard. Builds from the current branch link the C runtime statically for Windows x64 MSVC. The published v2.1.0 binary predates that change. Packaging is optional.

- `.\scripts\package.ps1 -Unsigned` writes the executable, standalone engine, migration helper, license and checksums to `dist\unsigned`. It verifies the Windows product name, file version and product version before packaging.
- `.\scripts\package.ps1 -Development` creates a temporary self-signed certificate in the current user's personal store, embeds the signed engine, signs the executable and launcher, writes checksums under `dist`, then removes the certificate and private key. The public launcher rejects this self-signed build.

The [Windows workflow](.github/workflows/windows.yml) tests pushes and pull requests. The initial `v2.1.0` tag publishes the unsigned package. Later version tags must match Cargo.toml and pass signing. The current signed path requires `ANSIBOX_PFX` and `ANSIBOX_PASSWORD` in the GitHub `release` environment, a trusted certificate and a successful timestamp. Hosted signing requires a separate integration. See the [Code signing policy](CODE_SIGNING.md).

## Feedback

[Share your experience or report a bug](https://github.com/sicksociety/ansibox/issues/new). Include your Windows version, lab template or command, what you expected and what happened. Please remove machine names, private paths, IP addresses and secrets from screenshots or log excerpts. See the [privacy policy](PRIVACY.md).

## License

AnsiBox is released under the [MIT License](LICENSE).
