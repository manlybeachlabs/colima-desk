These files are copied unchanged (except that the `import ColimaDomain` lines are dropped, so both of its modules build as one test module) from colima-desktop (https://github.com/mx0r/colima-desktop), MIT licence, see `LICENSE-colima-desktop`.
They are the real client side (`UnixHTTPClient`, `DockerEngineClient`, `DockerExecSession`, log and API decoding). `RealClientTests` runs them against `fake-dockerd`.
Files starting with `Domain_` come from its `ColimaDomain` module.
