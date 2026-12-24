# 92: Reconcile the existing signed-release decision

**What to build:** Identify what remains before the already chosen owner-managed signing plan can proceed.

**Phase:** 8 — Settings, component boundaries and updater recovery  
**Model:** S — Luna / Haiku  
**Type:** Investigation only  
**Status:** done

**Blocked by:** [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md)

## Scope

Read the existing roadmap ticket 27 on signed releases. Record only public prerequisites and ownership in this ticket. Never run a key wizard, access secrets, or change release trust.

## Acceptance criteria

- [ ] State whether public verification material and human approval are confirmed or unverified, and name the existing implementation handoff.
- [ ] Describe first trusted release, missing signatures and recovery questions without creating a second signing project.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md) owns execution and any measurements.

## Findings

| Prerequisite | State |
| --- | --- |
| Human choice of scheme | Recorded in [roadmap 27](../../roadmap/issues/27-signed-releases.md): self-managed Ed25519, both platforms |
| Public key `assets/update-public-key.hex` | **Absent** from this checkout |
| Setup wizard `.scratch/setup-update-signing.sh` | Named by roadmap 27 but **not found** in this checkout |
| Private key in Actions | **Unverified**; secrets were not read. No workflow references `TBIS_UPDATE_SIGNING_KEY` |
| Release signing and updater verification | Not implemented |

**Handoff:** roadmap 27 stays the only signing project. The owner creates the key pair (restoring or rewriting the wizard) and commits the public half; its code steps follow.

**Questions for that work**
- First trusted release: installed versions check no signature, so the first signed release reaches them on checksum alone. Verification starts with the version they install from it.
- Missing signature: a verifying updater refuses it, so every later release must be signed. Decide whether the release workflow fails when signing fails.
- Lost or leaked key: installed apps trust one built-in key. Without a second key or an agreed manual reinstall, neither case is recoverable by update.
