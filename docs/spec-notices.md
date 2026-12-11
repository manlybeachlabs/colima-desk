# Spec: Notices of pages a connection cannot show (O4)

Every sidebar row opens its page and looks normal. When the chosen connection cannot show the page, the page opens with a centred notice that says why and offers the action that fixes it (design `ux1-design`, O4; the owner's round-1 words: "all tabs should clickable, just have a notice"). This reverses shell-S71's words and its single "Switch host" button; shell-S71's rule (the notice takes the place of the page body, the target does not change when a page is opened) stays. Machines notices are in `docs/spec-install-colima.md` and `docs/spec-machines.md`.

Ids `notices-S01` to `notices-S09`; test ids are `<page>.notice.<reason>` for the notice and `<page>.notice.primary`, `.secondary`, `.tertiary` for its buttons in reading order (the first is the primary one), with the foot line `<page>.notice.foot`.

Words: **Switch Host…** and **Switch to a Cluster…** open the connection switcher (shell-S76) with the keyboard in its filter. A button that needs a page of the app (Show Pods, Install Colima on nas…, Add a Cluster…) opens it through the Navigator.

```gherkin
Feature: Notices

  Scenario: notices-S01 A Docker page on a cluster
    Given eks-staging (a Kubernetes cluster) is chosen
    When the person opens Containers, Images, Volumes, Networks or Activity Monitor
    Then the page says "eks-staging has no Docker" and "A cluster runs pods, not Docker containers. Its workloads are in Pods."
    And the buttons are Show Pods (the default; opens Pods) and Switch Host…, which opens the switcher

  Scenario: notices-S02 Pods and Services on a host without Colima
    Given nas (an SSH host without Colima) is chosen
    When the person opens Pods or Services
    Then the page says "nas has no Kubernetes" and "Pods and Services show a Kubernetes cluster. Turn Kubernetes on in a Colima machine, or open a cluster."
    And the buttons are Install Colima on nas… (the default; opens Machines on nas), Switch to a Cluster… and Add a Cluster… (opens Connections on its Add connection sheet)
    And a grey line says "nas runs Docker without Colima. With Colima installed, a machine can run Kubernetes (k3s)."

  Scenario: notices-S03 Pods and Services when no cluster is known at all
    Given nas is chosen and no connection is a cluster
    Then the buttons are Add a Cluster… (the default), then Install Colima on nas…; "Switch to a Cluster…" is left out

  Scenario: notices-S04 Pods and Services on a Colima machine with Kubernetes off
    Given the machine default has Kubernetes off
    Then the page keeps the words of kubernetes-S16, S17 and S38 ("Kubernetes is off for default", Turn On Kubernetes with its question and progress, Machine Settings…)
    And it gains Switch to a Cluster…, which opens the switcher

  Scenario: notices-S05 Commands on an SSH host
    Given prod-1 (deploy@10.0.1.10) is chosen
    When the person opens Commands
    Then the page says "Use prod-1 from your terminal", a card shows "docker context create prod-1 --docker host=ssh://deploy@10.0.1.10" under "Once, to make a Docker context" and "docker --context prod-1 ps" under "Then"
    And the buttons are Create the Context (the default; it only adds a Docker context), Copy Commands (both lines), and the foot link "Switch to This Computer"

  Scenario: notices-S06 Create the Context never overwrites
    Given a Docker context named prod-1 exists
    When it points at the same endpoint
    Then the line says "Your Docker context prod-1 already points here." and Create the Context is left out; Copy Commands keeps the second line
    When it points elsewhere
    Then the line says "A context named prod-1 points elsewhere." and the button is "Create prod-1-desk", whose commands use prod-1-desk
    And pressing Create the Context adds the context once and the card says "Created the Docker context prod-1."; nothing is ever replaced

  Scenario: notices-S07 Commands on a cluster
    Given eks-staging is chosen
    Then Commands says "eks-staging is a cluster" and "kubectl --context eks-staging get pods" to copy, with Copy Command (the default) and Switch Host…

  Scenario: notices-S08 Every page is clickable and none is dimmed
    Given any connection is chosen
    When the person presses any sidebar row or its chord
    Then the page opens, and a connection that cannot show it gives one of these notices in place of the page; the target does not change

  Scenario: notices-S09 Notices can be drawn
    Then each notice above can be drawn light and dark with `--world` and `--target` (remote-linux with prod-1, build-box or eks-staging; no-colima-linux)
```
