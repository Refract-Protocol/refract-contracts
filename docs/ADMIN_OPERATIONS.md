# Administrative Operations

Last checked against the workspace at commit `9aa314a` (all crates at version
`0.1.0`). Every entrypoint named below exists as a `pub fn` in the module shown.

## Batched governance operations

Recurring treasury schedules reserve their complete budget when created. A
keeper can execute at most one due period per call. Cancellation and exhaustion
release the unspent reserve; a schedule never authorizes spending beyond its
reserved asset balance.

## Operator CLI

The operator subcommands are exposed through `cargo xtask operator`. Run
`cargo xtask operator --help` to list them, or `cargo xtask operator <subcommand>
--help` for the arguments a specific subcommand takes. Each subcommand carries a
one-line description matching the operations documented above:

- `rescue` — rescue live excess tokens to the governance recipient.
- `batch` — submit a bounded batch of administrative operations.
- `schedule` — create, execute, or cancel a recurring treasury schedule.

## Deployment

Deploy with the current `scripts/deploy.py` invocation:

```bash
python3 scripts/deploy.py --config deployments/config.json
```

The `--config` value points at the deployment configuration file; the
configuration values it supplies (such as the network and contract settings)
come from `deployments/config.json`. Run `python3 scripts/deploy.py --help` to
confirm the accepted flags before deploying.
