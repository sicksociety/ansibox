# Privacy policy

This policy covers AnsiBox v2.1.0 on Windows. AnsiBox has no telemetry, analytics or automatic crash reporting. It does not send your lab inventory, logs or SSH keys to the project maintainers.

## On your computer

- The default data directory is `%USERPROFILE%\ansible-lab`. Setting `LAB_HOME` changes it. The directory contains OS images, VM disks, cloud-init configuration, profile and provisioning settings, SSH keys and known host records.
- The lab key has no passphrase. Profiles in the same data directory share it. AnsiBox installs the public key on the VMs and copies the private key, inventory, configuration and example playbook to the lab controller over SSH. Protect the controller and its backups as you would the original key.
- The executable extracts the embedded script into a temporary directory for the session. The dashboard retains up to 1,000 log entries in memory. Elevated workers receive the lab directory and command arguments and can return output through a local named pipe.
- The optional network migration script saves a backup of the NAT configuration under `%ProgramData%\AnsiBox-*.xml`. Treat backups and diagnostic output as private.

## Network access

Starting a lab can cause the following requests. Services and mirrors can receive your public IP address, request time, requested files and client information. Their own privacy policies apply.

| When | Destination and purpose |
| --- | --- |
| Downloading a release or submitting feedback | [GitHub](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement) hosts releases, source code and public issues. |
| Preparing an image | The host requests cloud images, sizes and checksums from [Debian](https://www.debian.org/legal/privacy) or [AlmaLinux](https://almalinux.org/p/privacy-policy/) and their mirrors. |
| Installing missing tools | If QEMU is missing, AnsiBox may invoke [Microsoft WinGet](https://privacy.microsoft.com/en-us/privacystatement) to obtain QEMU from its package source. |
| Booting guests | Cloud-init uses distribution package repositories. The AlmaLinux controller also requests collections from [Ansible Galaxy](https://www.redhat.com/en/about/privacy-policy). |
| Resolving guest hostnames | Guest DNS queries default to [Cloudflare](https://developers.cloudflare.com/1.1.1.1/privacy/public-dns-resolver/) and [Google Public DNS](https://developers.google.com/speed/public-dns/privacy). Choose other resolvers with `--dns` when creating a lab. |

SSH, SCP and Ansible contact lab VMs. Commands and playbooks you run can access additional systems or services of your choosing.

## Retention and removal

The lab remains on the host until you remove it. Follow the [cleanup instructions](README.md#cleaning-up) before removing the executable. Normal deletion preserves cached images and keys. **`delete --purge` removes the entire lab data directory**, including files other profiles may need. Remove any unneeded migration backups separately.

Use [GitHub Issues](https://github.com/sicksociety/ansibox/issues) for general questions. Public posts are visible to anyone. Redact names, addresses, paths and secrets before sharing diagnostics. Never post a private key or a VM disk.
