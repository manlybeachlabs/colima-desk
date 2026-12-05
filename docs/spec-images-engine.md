# Spec: images engine (ENG-T4b)

Images of a machine's Docker engine: list with in-use counts, pull with progress per layer, delete (with force), prune with the space freed, Docker Hub search and tags. Ids `images-engine-S01` to `S19`. Adapter `DockerImages` in `DeskEngine`, command `cdesk images`.

```gherkin
Feature: Images engine

  Scenario: images-engine-S01 The list shows every image with how many containers use it
    Given an engine with 3 images and 2 containers that use "nginx:1.27"
    When the person lists the images
    Then "nginx:1.27" shows 2 containers and the others show 0

  Scenario: images-engine-S02 An image without a name shows as dangling
    Given an image the engine lists with no tags or with "<none>:<none>"
    When the person lists the images
    Then it has no tags and is marked dangling

  Scenario: images-engine-S03 The newest image is first
    Given images created on different days
    When the person lists the images
    Then they are ordered newest first

  Scenario: images-engine-S04 A pull asks for the repository and the tag
    Given the reference "ghcr.io/owner/app:2.1"
    When the person pulls it
    Then the engine is asked for repository "ghcr.io/owner/app" and tag "2.1"
    And a reference without a tag pulls "latest", never every tag

  Scenario: images-engine-S05 A pull reports every layer
    Given an image with 2 layers
    When the person pulls it
    Then each layer reports Downloading with the bytes done and the bytes total, then Pull complete
    And the last line says the image was downloaded

  Scenario: images-engine-S06 A pull that fails halfway says why
    Given the engine reports "pull access denied" inside the stream
    When the person pulls the image
    Then the pull ends with the message and "image not found"

  Scenario: images-engine-S07 Stopping a pull closes the connection
    Given a pull in progress
    When the person cancels it
    Then the stream ends and the engine connection is closed

  Scenario: images-engine-S08 A malformed reference is refused before any call
    Given the text "Not A Ref!!"
    When the person pulls it
    Then they see "not a valid image name" and the engine was not called

  Scenario: images-engine-S09 Deleting an image removes it
    Given the image "alpine:3.20" that no container uses
    When the person deletes it
    Then the engine is asked to delete it without force

  Scenario: images-engine-S10 An image in use is not deleted without force
    Given a container uses the image
    When the person deletes it without force
    Then they see that the image is in use and how to force it

  Scenario: images-engine-S11 Force deletes an image in use
    Given a container uses the image
    When the person deletes it with force
    Then the engine is asked with force

  Scenario: images-engine-S12 A missing image says so
    Given an id the engine does not know
    When the person deletes it
    Then they see "image not found"

  Scenario: images-engine-S13 Prune removes dangling images
    Given 1 dangling image
    When the person prunes
    Then the engine is asked for dangling images only and reports what it deleted

  Scenario: images-engine-S14 Prune all removes every unused image
    When the person prunes with "all"
    Then the engine is asked for every unused image

  Scenario: images-engine-S15 Prune says how much space it freed
    Given the engine reports 92274688 bytes reclaimed
    When the person prunes
    Then the result holds the deleted ids (images and untagged names) and 92274688 bytes

  Scenario: images-engine-S16 Search finds Docker Hub repositories, best first
    Given the term "redis"
    When the person searches
    Then the exact match comes first, then official images, then the most stars

  Scenario: images-engine-S17 Tags of a repository show their platforms
    Given the reference "redis"
    When the person asks for its tags
    Then each tag shows its date and its linux platforms, and attestations are left out
    And a reference of another registry gives no tags

  Scenario: images-engine-S18 Docker Hub limits are explained
    Given Docker Hub answers 429 or is unreachable
    When the person asks for tags
    Then they see that Docker Hub is limiting requests or is not reachable, and the images list still works

  Scenario: images-engine-S19 The command line walks the whole flow
    Given the fake engine with the busy-20 scenario
    When the person runs "cdesk --json images ls", "pull", "rm", "prune"
    Then each prints one JSON result, and a missing image exits with a failure and an error object
```
