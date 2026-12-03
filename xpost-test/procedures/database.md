# Experiment database

Protocol V1 stores new measurements in the NAS database `experiments`.
The historical SQL files in `xpost-test/sql/` document previous storage layouts.
The runner uses the schema in [protocol_v1.sql](../sql/protocol_v1.sql).

## TR3000 settings

The runner reads `/root/.db` when a selection first needs PostgreSQL.
Use a regular file with owner root and mode `0600`.
Set all five keys in the file.

```dotenv
PGHOST=<NAS address>
PGPORT=5432
PGUSER=experiment_rw
PGPASSWORD='<password>'
PGDATABASE=experiments
```

Use one assignment per line. Use a port from 1 through 65535.
The parser skips blank lines and full-line comments.
Each key can occur once. The parser rejects unknown keys and empty values.
Whitespace outside a value is optional.
Inside single quotes, every character is literal until the closing quote.
Inside double quotes, use `\"` for a quote and `\\` for a backslash.
The parser expands no variables and runs no commands.
For an unquoted value, whitespace followed by `#` starts a comment.
The parser accepts whitespace and a comment after a quoted value.

The connection uses PostgreSQL without TLS. Use the trusted experiment network.
Plan selections and `dev` do not read the file.

## Prepare a new collection

The runner connects to the database in `PGDATABASE`.
It manages Protocol V1 objects in the `release` schema.
The schema contains 12 shared `bench_` tables and 30 tables per mode.
For example, `release.bench_run` tracks attempts and `release.hal_exec_batch` holds HAL batches.

A new `all`, `medium`, or `exec_bench` collection initializes an empty `release` schema.
It uses [protocol_v1.sql](../sql/protocol_v1.sql).
In an existing schema, missing tables or incompatible columns stop collection.
The runner preserves existing tables and their rows.

New collection can extend the known seven-workload CHECK constraints for AOT, JIT, and rBPF.
The change adds `matmul` to the allowlist and preserves existing rows.
Other incompatible workload CHECK constraints stop collection.

When a table definition changes the measurement contract, collect fresh measurements for the affected experiments.
Keep historical rows under their original measurement contract.
Use retry or resume after an interruption under the same contract.

New collection takes the exclusive schema lock during preparation.
Collection and resume hold shared locks. An active run prevents schema changes by another runner.
If the schema guard disconnects, the runner stops. A write in flight still holds its connection's shared lock.

### Prepare the schema in pgAdmin

Use an authorized database administrator session. Open Query Tool on `experiments`.
On a new target, prepare an empty `release` schema for the writer.

```sql
BEGIN;
DO $$
BEGIN
    IF current_database() <> 'experiments' THEN
        RAISE EXCEPTION 'Expected database experiments';
    END IF;
END $$;
CREATE SCHEMA IF NOT EXISTS release;
GRANT USAGE, CREATE ON SCHEMA release TO experiment_rw;
COMMIT;
```

The writer owns the objects it creates. Database-level CREATE is unnecessary.
For administrator-owned objects, apply [protocol_v1.sql](../sql/protocol_v1.sql) to the empty schema.
Grant the writer `USAGE` and `CREATE` on `release` for new collection.
Grant `SELECT` and `INSERT` on its Protocol V1 tables.
Grant `UPDATE` on `release.bench_run` and `EXECUTE` on `release.bench_valid_bounds(bigint[])`.

### Read-only checks and resume

The `db-preflight` selection reports the database name, role, and permissions on `release`.
Preflight checks the columns and required privileges on all 132 tables.
It also checks primary keys, foreign keys, and the column groups that CHECK constraints cover.
For byte lengths, it checks the equality predicates from the Protocol V1 definition.
The predicates include the EXB2 request, golden response, and recorded response in each mode.
These constraints must also cover rows already in the table.
An enforced `NOT VALID` constraint still checks new rows.
New collection, preflight, and resume reject direct EXB2 length comparisons that exclude the required byte count.
They accept additional length comparisons that permit the required byte count.
New collection, preflight, and resume reject unexpected active write triggers on managed tables.
Resolve the reported constraint or trigger before collecting data.
Preflight and resume leave the schema intact. Resume recovers the original records.
Compatible tables can retain auxiliary non-unique indexes.
A reconnect acquires a shared lock for the connection and does no DDL.
Plan selections and `dev` do not access PostgreSQL.

## Check the runner

1. Set `run = ["db-preflight"]` in `xpost-test/profile.toml`.
2. Rebuild the runner for TR3000. Use the normal build and deployment script.
3. Check exit status and database identity. Expect `experiments`, `experiment_rw`, and 132 tables in `release`.
4. Use `all-preflight` for the separate deployment, capture, and database checks before a campaign.

Both preflight selections use the bare `./xpost-test` command.
Wait for maintainer approval before starting a campaign.
