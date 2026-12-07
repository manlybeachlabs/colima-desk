# Test cases: the cdesk command itself

`cdesk` is an internal tool for development and tests, not shipped in the app ([cdesk.md](cdesk.md)). Test names start with the case id. The areas' own commands (machines, containers, contexts…) have their cases with their engines.

| Id | Title | Priority | Test name |
|---|---|---|---|
| CASE-CDESK-01 | `cdesk --version` says "dev" when it runs outside an app bundle (always: it is not shipped in the app), a bundle's version and build otherwise, never a number written in the source | P1 | `CDeskVersionTests.CASE_CDESK_01_version_reads_the_app_bundle` |
