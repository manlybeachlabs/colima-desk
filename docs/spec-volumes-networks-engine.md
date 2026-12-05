# Spec: volumes and networks engine

Adapters `DockerVolumes` and `DockerNetworks` (Sources/DeskEngine/Docker) and the commands `cdesk volumes` and `cdesk networks`.
Product words: a volume is storage a container keeps; a network lets containers talk to each other.

```gherkin
Feature: Volumes
  Scenario: volumes-networks-engine-S01 List volumes with sizes and users
    Given a machine with volumes, some used by containers
    When I list volumes
    Then each volume shows its name, driver, size in bytes and the names of the containers that use it

  Scenario: volumes-networks-engine-S02 Size unknown
    Given the engine reports no usage for a volume (size -1)
    When I list volumes
    Then that volume has no size, shown as a dash

  Scenario: volumes-networks-engine-S03 Create a volume
    When I create a volume named "data"
    Then it exists, unused, and the list shows it

  Scenario: volumes-networks-engine-S04 Remove a volume
    When I remove an unused volume
    Then it is gone

  Scenario: volumes-networks-engine-S05 Remove a volume in use
    Given a container uses the volume
    When I remove it without force
    Then I get "in use" and the volume stays

  Scenario: volumes-networks-engine-S06 Remove a missing volume
    When I remove a volume that does not exist
    Then I get "volume not found"

  Scenario: volumes-networks-engine-S07 Prune volumes
    When I prune volumes
    Then unused volumes are removed and I see their names and the bytes given back

Feature: Networks
  Scenario: volumes-networks-engine-S08 List networks
    When I list networks
    Then each network shows id, name, driver, scope, subnet, gateway and the containers attached

  Scenario: volumes-networks-engine-S09 Inspect a network
    When I inspect a network by name or id
    Then I see all its details; an unknown name gives "network not found"

  Scenario: volumes-networks-engine-S10 Create a network
    When I create a network "backend" with driver bridge
    Then it exists and the list shows it

  Scenario: volumes-networks-engine-S11 Remove a network
    When I remove an unused network
    Then it is gone

  Scenario: volumes-networks-engine-S12 Built-in networks stay
    When I remove bridge, host or none
    Then it is refused and nothing is sent to the engine

  Scenario: volumes-networks-engine-S13 Network in use
    When I remove a network with containers attached
    Then I get "in use"

  Scenario: volumes-networks-engine-S14 Prune networks
    When I prune networks
    Then unused networks are removed and I see their names

Feature: Command line
  Scenario: volumes-networks-engine-S15 Volumes table and JSON
    When I run "cdesk volumes ls"
    Then I see a table; with --json I see {"ok":true,"data":[...]}

  Scenario: volumes-networks-engine-S16 Volume commands
    When I run create, rm and prune
    Then they act on the chosen machine (--machine, default: the first running machine)

  Scenario: volumes-networks-engine-S17 Networks table, inspect, create, rm
    When I run "cdesk networks ls|inspect|create|rm"
    Then they print a table or JSON

  Scenario: volumes-networks-engine-S18 Errors
    When a command fails
    Then the message and a hint are printed and the exit status is 1

  Scenario: volumes-networks-engine-S19 Names with odd characters
    When a volume or network name has spaces or "+"
    Then it is escaped in the engine path and works
```
