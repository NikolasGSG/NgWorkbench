# S1 — Debian 13 Install Plan (ThinkPad host)

Server workstream step S1 · 2026-12-29 · Status: **CANCELLED BY D-038 (2026-12-29) BEFORE EXECUTION — DO NOT EXECUTE.** (Was: APPROVED FOR OWNER EXECUTION (D-037, tailnet-SSH variant §4.4). Nothing was installed or changed on any machine.) The app relocalizes to this Mac; see docs/RELOCALIZATION-PLAN.md.

Companions: PHASE-SEQUENCE.md (S1 gate), SERVER-OPERATIONS.md (runbook), DECISIONS.md D-019/D-020/D-022/D-023/D-026, ARCHITECTURE.md §§18–20.

> This plan is executed physically by the owner at the laptop. No access to the laptop was available, no accounts/credentials were created, and no passwords, keys, or tailnet addresses are recorded anywhere. Approval of this plan authorizes only the exact steps below.

## 0. Basis and warnings

- Host: Lenovo ThinkPad, i5-3230M, 4 GB RAM, 224 GB SSD (owner-confirmed specs; exact model not recorded).
- **The install wipes the entire SSD.** Owner confirmed no data to preserve (F3). There is no rollback to the previous OS after partitioning starts.
- Keep the laptop on AC power for the whole install (old battery may not hold charge, SERVER-OPERATIONS §5) and prefer wired Ethernet for the install (Wi-Fi may need firmware).
- LUKS passphrase loss = total data loss. Choose a long passphrase (recommend ≥5 random words), store it only in the owner's offline password manager/escrow. Never type it into chat, docs, or logs. The same applies to user/root passwords and the Tailscale auth.
- Sources: Debian 13 (trixie) Installation Guide §6.3.4/§6.4 (debian.org/releases/trixie/amd64), fetched 2026-12-29.

## 1. Installation media (prepared on the Mac)

1. Download the current Debian 13 amd64 **netinst** ISO from debian.org, and verify its SHA256 against the official `SHA256SUMS` before writing (Installation Guide §4.7).
2. Write it to a USB stick (≥4 GB; the stick is erased). On macOS, identify the device with `diskutil list external`, unmount it, then write with `dd` (example only — substitute the verified device from `diskutil list`, never guess):
   `sudo dd if=debian-13.x-amd64-netinst.iso of=/dev/rdiskN bs=4m status=progress`
3. Optional second USB (only if Wi-Fi/Ethernet drivers report missing firmware during install): FAT32 stick containing the unpacked firmware tarball from `https://cdimage.debian.org/cdimage/firmware/trixie/` at the root or a `/firmware` directory (Guide §6.4.1). Official netinst images may already include non-free firmware since Debian 12 (§6.4); this stick is only a fallback.

## 2. BIOS/UEFI exact changes (shown for approval — minimal set)

| Setting | Planned value | Why |
|---|---|---|
| Boot mode | **UEFI** (not Legacy/CSM) | Debian amd64 EFI install + Secure Boot support |
| Secure Boot | **Enable** (default) | Shim-signed GRUB/kernel support in Debian 13 (Guide §3.6.4). **Stop condition:** if the installer media refuses to boot with Secure Boot on, stop and report — do not silently disable it; disabling needs a separate noted decision. |
| Boot order (install) | USB HDD first | Boot the installer |
| Boot order (after install) | Internal SSD first, USB second | Normal boots from disk |
| Wake-on-LAN / Wake-on-AC | Leave current/default | No change proposed |
| Power-on with AC attach | Leave current/default | No change proposed |

No BIOS supervisor password changes, no Computrace/AMT changes, no other settings are proposed.

## 3. Installer answers (exact)

| Prompt | Planned answer |
|---|---|
| Boot | Graphical install from USB (UEFI entry) |
| Language / country / locale | Owner's choices (English recommended; country sets timezone+mirror) |
| Keyboard | Owner's physical keyboard layout |
| Network | Wired Ethernet DHCP (temporary LAN addressing is install-only; after install the host is reached via Tailscale). If only Wi-Fi: connect with WPA passphrase at the laptop; load firmware per §1 fallback if prompted |
| Hostname | `ngworkbench` |
| Domain | Leave blank |
| Root password | **Leave blank** (root account disabled; sudo installed for first user — Guide §6.3.2.1) |
| First user | Owner-chosen username + strong password (sudo member). **Not recorded in any document.** |
| Clock/timezone | UTC (recommended for a server; installer hardware-clock = UTC) |
| Partitioning | **Guided — use entire disk — encrypted LVM** (D-026 LUKS), then the guided scheme **“Separate /srv and /var partitions; swap limited to 1GB (for server)”**. Confirm the wipe when prompted. |
| LUKS passphrase | Owner-chosen long passphrase (see §0). The installer then overwrites the disk with random data before partitioning — this takes a while on 224 GB; keep AC power and wait. |
| Resulting layout | ESP (FAT32, EFI, installer-sized) + unencrypted `/boot` (ext4, installer-sized) + LUKS container (rest of disk) containing LVM: `/`, `/var`, `/srv`, swap (1 GB). `/boot` holds only kernel/initrd/GRUB — no secrets (standard Debian arrangement). |
| APT mirror | Default (`deb.debian.org`, https) |
| Scan additional media | No |
| Participate in package popularity | No (decline) |
| Software tasks | **Only “Standard system utilities”. Deselect “Desktop environment” (pre-selected GNOME — Guide §6.3.6.2), “SSH server”, print services, and everything else.** |
| GRUB | Install to ESP on the internal disk (default) |
| Clock UTC question | System clock set to UTC: Yes |

Expected partition confirmation screen (verify before writing): ESP + `/boot` + encrypted volume with `/`, `/var`, `/srv`, swap inside. If anything differs materially (second disk prompts, unexpected schemes), stop and report before confirming.

## 4. First-boot configuration (physical console, in this order)

Still S1. Run as the first user with `sudo`. Exact commands shown for approval; alternatives need re-approval.

1. **Update first:** `sudo apt update && sudo apt full-upgrade -y`, reboot if the kernel changed; verify `uname -r` and that the LUKS passphrase unlock still works after reboot.
2. **Tailscale** (D-020; account creation/auth is the owner's own action in their browser — never share tailnet keys/addresses in logs):
   - Add the official Tailscale Debian repo and install `tailscale` (per tailscale.com/download/linux/debian instructions at execution time; record package version, not any auth URL/key).
   - `sudo tailscale up` and authenticate as owner. Verify `tailscale status` and note only “reachable via tailnet” in documents (no addresses recorded).
3. **Firewall before any service exposure** — nftables, default-deny inbound:
   ```
   table inet filter {
     chain input { type filter hook input priority 0; policy drop;
       iif "lo" accept
       ct state established,related accept
       iif "tailscale0" accept
     }
     chain forward { type filter hook forward priority 0; policy drop; }
     chain output { type filter hook output priority 0; policy accept; }
   }
   ```
   Written to `/etc/nftables.conf`, `sudo systemctl enable --now nftables`. No public ports are opened; outbound stays allowed for apt/Tailscale coordination (UDP hole-punching) — inbound remains default-drop including on the physical LAN.
4. **SSH (owner sub-choice at approval):**
   - *Recommended:* install `openssh-server`, set `ListenAddress <tailsnet-ipv4>` (value read on-host, never recorded here), `PasswordAuthentication no`, `PermitRootLogin no`; owner adds their Mac's public key to `~/.ssh/authorized_keys` (private key never leaves the Mac). `sudo systemctl enable --now ssh`.
   - *Alternative:* no SSH installed in S1; administration stays at the physical console until S2 decides.
5. **Power behaviour** (SERVER-OPERATIONS §5): in `/etc/systemd/logind.conf` set `HandleLidSwitch=ignore`, `HandleLidSwitchDocked=ignore`, `IdleAction=ignore`; then `sudo systemctl mask sleep.target suspend.target hibernate.target hybrid-sleep.target`. No BIOS power changes beyond §2.
6. **Updates:** install `unattended-upgrades`, configure **security updates only**, automatic reboot **disabled** (reboots stay manual/approved). `sudo systemctl enable --now unattended-upgrades`.
7. **No other services.** No desktop, no web/print/database servers, no unused daemons beyond Debian defaults in a minimal install. (Service user `ngworkbench`, key file, and the API itself are S2.)

## 5. S1 exit verification (owner runs, pastes sanitized output; no addresses/secrets)

- `lsblk -f` — ESP + `/boot` + LUKS container + LVM volumes as planned
- `sudo cryptsetup luksDump` on the container device — LUKS2 active (cipher line only; **no key/slot secrets are ever printed by this command, but paste only the Version/Cipher/MK bits lines**)
- `ss -tlnp` — only expected listeners (nothing on public interfaces; SSH only on tailnet if §4.4 recommended path chosen)
- `sudo nft list ruleset` — default-drop input as §4.3
- `systemctl is-enabled nftables tailscaled unattended-upgrades` (+ `ssh` if installed); `systemctl --failed` empty
- `tailscale status` (paste truncated/redacted by owner if it shows device IPs — only “host visible on tailnet” is needed)
- `df -h`, `free -h`, `uptime`, `uname -a`, `apt list --upgradable 2>/dev/null | head`

The S1 checkpoint is then recorded in progress.md (versions/dates only) and updates SERVER-OPERATIONS host inventory (OS installed, LUKS active, firewall on — no addresses).

## 6. Failure handling

- Installer media won't boot (Secure Boot): stop, report exact screen — decision needed before disabling Secure Boot.
- No network/firmware during install: use §1 firmware USB, or wired Ethernet, or stop and report the missing device.
- Power loss mid-install: restart the installer from the beginning (disk state is disposable).
- LUKS passphrase forgotten after install: reinstall (no data exists yet to lose in S1).

**Gate reminder:** execution of §§2–4 requires the owner's explicit INSTALL approval of this exact plan (CR-001 §6/D). Approval of S1 does not authorize S2 service deployment, credential creation beyond §4, or any router/firewall changes outside the host itself.
