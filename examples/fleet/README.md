# Fleet examples

Vizier as a cluster, on one machine, for trying it out. Each folder is a complete scenario.

| Scenario | Runs | Use it when |
|---|---|---|
| [`single-master`](single-master) | One master (which serves vizier's own bus) and two workers | You want to scale out workers and can accept a pause while the master restarts |
| [`high-availability`](high-availability) | Two control nodes, two workers, two HTTP gateways, a channels node, a gRPC gateway and three NATS servers | Losing one control node, worker or NATS server must not stop the cluster |

Both include PostgreSQL and an S3 store, which every cluster needs.

```sh
cd single-master            # or high-availability
cp .env.example .env        # and fill it in
docker compose up -d
```

The WebUI is on <http://localhost:9999> and the gRPC API on `localhost:50051`.

To use the offline `dummyplug` model server instead of a real provider (needs the `dummyplug`
submodule):

```sh
docker compose -f docker-compose.yml -f compose.dummyplug.yml up -d
```

Run one scenario at a time: they share ports, a Compose project name and data volumes. To switch a
cluster to the other scenario and keep its data, run `docker compose down`, copy `.env` across (the
single master also needs `VIZIER_BUS_TOKEN` in it), and
start the other one.

## Running an image of this checkout

The `Dockerfile` packages an already built Linux binary, so build that first. From the repository
root, on Linux or WSL (`amd64`; use `arm64` throughout on ARM):

```sh
just install
cargo build --release -p vizier
mkdir -p vizier-v0.0.0-amd64
cp target/release/vizier vizier-v0.0.0-amd64/
tar -czf vizier-v0.0.0-amd64.tar.gz vizier-v0.0.0-amd64
docker build --build-arg VERSION=0.0.0 --build-arg TARGETARCH=amd64 -t vizier:dev .
rm -r vizier-v0.0.0-amd64 vizier-v0.0.0-amd64.tar.gz
```

Then set `VIZIER_IMAGE=vizier:dev` in the scenario's `.env`.

The full guide is [Running a Cluster](../../docs/src/fleet/guide.md).
