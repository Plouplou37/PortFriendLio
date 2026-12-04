# syntax=docker/dockerfile:1
#
# Egress proxy: a minimal Squid that only tunnels to the AI provider.
# See squid.conf for the allowlist and docs/SERVICE_CONTRACTS.md for its role.
FROM alpine:3.24.4@sha256:f59abe656b692d901e184be3445e084786602108599d2a51d229c0f5a48c71bf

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
