# Spec: the target chip (SHL-T1, v0.3)

A **target** is where the pages act: a Colima machine, an SSH host running Docker, or a Kubernetes cluster context. The Rust app has one chosen target at a time; the **target chip** in the toolbar names it, shows whether it answers, and chooses another. It takes the place of the Swift app's machine picker (`docs/spec-shell.md` `shell-S05` to `S12`) and is the same idea for more kinds. Ids `targets-S01` to `targets-S06`. Words and look: `docs/spec-shell.md` `shell-S62` to `S64`.

Folders: `crates/desk_model/src/target.rs` (types), `crates/desk_state/src/shell.rs` (choice), `crates/desk_ui/src/shell/toolbar.rs` (chip).

> **Replaced in part (round R06, `docs/spec-connections-ia.md`).** There is no target chip and no dimmed row: a window shows one
> connection (ia-S06), the Colima window picks its machine in the subtitle (ia-S12), and the sidebar shows only the rows that fit the
> connection (ia-S18). The first choice (targets-S01) is made inside the window's connection only (ia-S16). The rest stands.

## Rules

- The chosen target lives in the shell's state only; every page reads it (`PageEnv::target`) and is built again when it changes.
- What a target can show is `Capabilities::for_kind`: a machine shows every Docker page, Machines, Commands and Activity Monitor; an SSH host the Docker pages and Activity Monitor; a cluster Pods and Services. A page the target cannot show is left out of the sidebar (ia-S18), and opens with its notice from a key or a jump.
- An unreachable target can still be chosen; its pages then show their own unreachable state (the reason in words, the way out).
- The first choice, inside the window's connection (ia-S16), is the Colima machine `default` when it answers, else the first target that answers, else the first. A target chosen before stays chosen when the list loads again (Refresh). `--target <id>` overrides the first choice.

```gherkin
Feature: Targets

  Scenario: targets-S01 The window opens on default when it answers, else the first target that does
  Scenario: targets-S02 A target chosen before stays chosen when the list loads again
  Scenario: targets-S03 An unreachable target says why in words (Not answering, Unknown host key, Sign-in refused, Login expired, No Docker, Stopped)
  Scenario: targets-S04 A failing world leaves a state the shell can draw
  Scenario: targets-S05 A page is available by what the target can do
    Note (platform): the same on every system; an SSH host is reached with the system's `ssh`, which the Linux build finds on the PATH like the Mac build
  Scenario: targets-S06 Page ids round trip (the shell's page and the registry's)
```
