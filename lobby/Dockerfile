FROM --platform=$BUILDPLATFORM ghcr.io/astral-sh/uv:0.11.21 AS uv
FROM --platform=$BUILDPLATFORM python:3.13-slim AS deps
COPY --from=uv /uv /usr/local/bin/uv
ARG TARGETARCH
COPY requirements.txt /
RUN case "$TARGETARCH" in amd64) arch=x86_64;; arm64) arch=aarch64;; *) exit 1;; esac && \
    uv pip install --target /deps --only-binary :all: --python-platform "$arch-unknown-linux-gnu" -r /requirements.txt
FROM python:3.13-slim
COPY --from=deps /deps /usr/local/lib/python3.13/site-packages/
COPY service.py accounts.py clans.py db_pool.py feedback.py fixtures.py ladder.py migrate.py packages.py /
COPY migrations /migrations
COPY web /web
USER 65532:65532
ENTRYPOINT ["python","-B","/service.py"]
