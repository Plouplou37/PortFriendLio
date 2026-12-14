# syntax=docker/dockerfile:1
#
# Egress proxy: a minimal Squid that only tunnels to the AI provider.
# See squid.conf for the allowlist and docs/SERVICE_CONTRACTS.md for its role.
FROM alpine:3.25.0@sha256:69447917796609cfd4bc55d0e4989e311549510ca3c5ee4eb768e25dce5f78bc

# hadolint ignore=DL3018 -- the base image digest pins the Alpine release; squid
# follows that release's security updates.
RUN apk add --no-cache squid \
 && rm -f /etc/squid/squid.conf.default /etc/squid/squid.conf.documented

COPY --chmod=0444 squid.conf /etc/squid/squid.conf

# Fail the build if the configuration doesn't parse.
RUN squid -k parse -f /etc/squid/squid.conf

# The package creates the unprivileged `squid` user (uid/gid 31).
USER squid:squid
EXPOSE 3128

# -N: stay in the foreground, no daemon/SMP kids (Docker supervises the process).
ENTRYPOINT ["squid", "-N", "-f", "/etc/squid/squid.conf"]
