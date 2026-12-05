# Spec: stats and files engine (ENG-T4a)

Resource samples of containers and machines, and the files inside a container, from the Docker Engine of a machine; `cdesk stats` and `cdesk files`. Ids `stats-files-engine-S01` to `S19`.

```gherkin
Feature: Resource samples

  Scenario: stats-files-engine-S01 CPU is a percentage worked out from two readings
    Given a sample whose CPU counter rose by 200 ms while the machine's counter rose by 4 s (1 s on each of 4 CPUs)
    Then the container shows 20 percent of one CPU

  Scenario: stats-files-engine-S02 The first sample has no earlier reading
    Given a sample with no earlier reading and no baseline from the engine
    Then CPU shows 0 percent and memory, network and block I/O still show their values

  Scenario: stats-files-engine-S03 Memory leaves out the cache
    Given a sample with 100 MB used of which 30 MB is file cache
    Then the container shows 70 MB used, on either generation of Linux control groups

  Scenario: stats-files-engine-S04 Network adds up every interface
    Given a container with two network interfaces
    Then received and sent bytes are the sums over both

  Scenario: stats-files-engine-S05 Block I/O adds up reads and writes
    Given a sample listing reads and writes on two devices
    Then block read and block write bytes are the sums

  Scenario: stats-files-engine-S06 A running container streams a sample about every second
    Given a running container
    When the person asks for its stats
    Then a sample arrives about every second until the person stops asking

  Scenario: stats-files-engine-S07 A stopped container shows zeros
    Given a stopped container
    Then every value of its sample is 0

  Scenario: stats-files-engine-S08 An unknown container is reported in words
    When the person asks for the stats of a container that does not exist
    Then the error says no container with that name or id exists

  Scenario: stats-files-engine-S09 Machine totals add up the containers
    Given samples of three containers
    Then the machine total is their sum

Feature: Files inside a container

  Scenario: stats-files-engine-S10 A folder lists its entries
    Given a container with a folder "/etc"
    When the person lists "/etc"
    Then each entry shows name, full path, kind, size, modified time and mode like "-rw-r--r--"

  Scenario: stats-files-engine-S11 Folders come first, then names in order
    When the person lists "/"
    Then folders are listed before files, each group in alphabetical order

  Scenario: stats-files-engine-S12 A file is read as bytes
    When the person reads "/etc/hostname"
    Then the bytes of the file are returned

  Scenario: stats-files-engine-S13 A large file stops at the limit
    Given a file larger than the limit
    When the person reads it with a limit
    Then only the first bytes up to the limit are kept and the rest is not held in memory

  Scenario: stats-files-engine-S14 Reading a folder is refused in words
    When the person reads a folder as a file
    Then the error says it is a folder

  Scenario: stats-files-engine-S15 A missing path is reported in words
    When the person lists or reads a path that does not exist
    Then the error says the path was not found in the container

  Scenario: stats-files-engine-S16 A link shows where it points
    Given a link entry
    Then its kind is link and its target is shown

  Scenario: stats-files-engine-S17 Archives with long names and padding are read right
    Given an archive with a name longer than 100 characters and files not a multiple of 512 bytes
    Then every name, size and content is read correctly, also when the data arrives in small pieces

Feature: Command line

  Scenario: stats-files-engine-S18 cdesk stats prints a table or JSON
    When the person runs "cdesk stats <container>" or adds "--json"
    Then a table of CPU, memory, network and block I/O shows, or JSON with the same values

  Scenario: stats-files-engine-S19 cdesk files lists and prints files
    When the person runs "cdesk files ls <container> <path>" or "cdesk files cat <container> <path>"
    Then a table of entries or the file's text shows, and with "--json" the same as JSON
```
