# Help wanted: send designs straight to Brother and Baby Lock machines

Status: **open for contributors** (PLAN.md D-75). The core team sews on a Pfaff and has no Brother
machine to test on, so this is written for people who own one. Today Kasnak puts designs on a USB
stick (MC-05); this work adds sending without a stick.

## What we want

1. **Brother Skitch (PP1) over Bluetooth LE.**
2. **Brother and Baby Lock machines with Wireless LAN, over the home network.**

Both appear as **Send to machine** in the export dialog when a machine is found, beside
"Save to USB stick". The design is checked first against the machine's profile: file format,
hoop size, needle count and the check limits (D-66). The user always confirms before anything is
sent.

## Ground rules

- **Clean room** (CONTRIBUTING.md): no code from other projects. Brother's software and other
  embroidery apps are included, open-source ones too, whatever their licence. Write down what
  you *observe* first, then implement from your notes.
- **Your own machine only.** Observe the traffic between your machine and its official app on
  your own network or radio. Never use anyone else's device, account or cloud service.
- **No firmware changes.** Kasnak only sends design files the machine already accepts from a USB
  stick. Nothing else is written to the machine.
- **Fail safe.** If anything is unexpected (an unknown reply, a lost connection, a time-out),
  stop and tell the user. Never retry blindly into a half-written transfer.
- **Optional and desktop-only.** Users who never pair a machine are not affected. The web edition
  stays without it.

## Todo

### Protocol notes (first, before any code)
- [ ] `docs/formats/brother-skitch-ble.md`:
  - discovery and pairing;
  - services and characteristics;
  - message framing;
  - how a design file is split, sent and acknowledged;
  - error replies;
  - observed time-outs;
  - the machine models and firmware versions you tested.
- [ ] `docs/formats/brother-wlan.md`: the same for Wireless LAN machines (discovery on the
  network, transfer, replies).

### Engine and desktop
- [ ] A new crate, `crates/kasnak-machine`, with a `MachineLink` trait:
  - `discover()` (found machines with model and name);
  - `send(bytes, format, progress)`;
  - `cancel()`.
  It also needs a fake device for tests. No platform code in the trait.
- [ ] A Bluetooth LE transport: suggested crate `btleplug` (MIT/Apache-2.0). Check it with
  `cargo deny` (dependencies must be AGPL-3.0-compatible).
- [ ] A network transport for Wireless LAN machines.
- [ ] Tests against the fake device:
  - framing and splitting;
  - acknowledgements;
  - a time-out mid-transfer;
  - an unknown reply;
  - cancel.
- [ ] Desktop commands, plus an optional `HostApi.machines` in `packages/engine-api`:
  - `machine_discover`;
  - `machine_send`, with progress over a channel;
  - `machine_cancel`.

### Interface
- [ ] **Export dialog:**
  - a "Send to machine" target;
  - a machine picker, remembered per machine profile like the USB stick target;
  - a progress bar;
  - cancel.
  Every string goes in all five languages (en, tr, de, es, fr).
- [ ] **Machine profiles:** mark which profiles can receive designs this way, and how.

### Before it ships
- [ ] A manual test checklist, run on each real machine model:
  - send small, large and multi-colour designs;
  - a hoop that is too small (refused before sending);
  - cancel halfway;
  - switch the machine off mid-transfer;
  - send twice in a row.
- [ ] `docs/desktop.md` and the user help: how to pair the machine and what to do when it isn't
  found.
- [ ] `docs/tools-catalogue.md`: MC-01 from "community" to ✅ with the tested models.

## Where to start

Read `PLAN.md` (D-66 for check limits, D-75 for this task), `docs/contracts.md` and
`crates/kasnak-formats` (PES/PEC writing). Open an issue or a draft pull request early with your
protocol notes; we review the notes before the code.
