# ADR-0027: Contract-first API

Status: Accepted
Date: 2026-12-04

## Context

The web app talks to the API through a TypeScript client generated from the API's OpenAPI description ([ADR-0004](0004-nextjs-ui-only-generated-api-client.md)), and CI already fails when that description and the client's copy differ ([ADR-0016](0016-ci-quality-gates.md)).

The work is split into **waves**, and within a wave the backend and the web are built **in parallel**, often by different agents. Whatever they agree on, the shape of each request and response, is the seam between them.

Wave 1 taught two lessons:

- The backend and the web were built against a **hand-written** description of the API. The description and the code **drifted apart**.
- One test didn't catch the drift because it **computed its expected value with the same logic as the code under test**. A test like that can only ever agree with the code, so it proves nothing.

## Options considered

- **Code first, contract afterwards.** The backend is built, the description is generated, and the web follows. No drift, but no parallel work either: the web waits for the backend.
- **A hand-written contract** (prose or hand-written OpenAPI) that both sides build against. Parallel, but there are two sources of truth, and that is how wave 1 drifted.
- **Contract first, generated from code.** Each wave starts by writing the API's types and routes in Rust with **stubbed handlers**, generating the OpenAPI description from them and regenerating the web client. Both sides then build against that.

## Decision

- **Each wave starts with a contract pull request**: the Rust request and response types and the route declarations, with handlers that only answer "not implemented"; the OpenAPI description generated from that code; and the regenerated web client. It merges before any feature work.
- **Then the backend and the web build in parallel** against it. The backend fills in the handlers; the web builds screens on the generated client.
- **The contract only changes through the Rust code.** A change made mid-wave regenerates the description and the client in the same pull request. Nobody edits the generated files by hand.
- **The generated OpenAPI description is the only source of truth for request and response shapes.** Prose documents explain behaviour and point to it rather than restating fields.
- **CI fails on drift**, through the existing check that compares the generated description with the committed one.
- **Tests assert fixed expectations.** Expected values are written out literally in the test ("3.0 % of a 5,000 € budget is 150 €", "a user from another circle gets 404"), never recomputed with the logic being tested.

An analogy: two teams agree on the exact shape of a plug before one builds the socket and the other the appliance. And you don't mark your homework with an answer key you wrote using the same method: if the method is wrong, both agree.

## Consequences

- ✅ The web and the backend work in parallel on a shared, machine-checked contract, and drift becomes a red build instead of a surprise.
- ✅ The web uses the real generated types from day one, not guesses.
- ✅ Tests with fixed expectations catch logic errors that self-confirming tests miss.
- ➖ A short sequential step at the start of each wave: the contract pull request must merge before parallel work begins.
- ➖ Stubbed routes sit on `main` until they are filled in, so a wave isn't finished while any route still answers "not implemented".
- ➖ Designing the contract up front means deciding some details before the implementation teaches us anything. Mid-wave changes are allowed, but each one goes through the regenerate-and-commit path.
- ➖ Literal expected values take effort to work out by hand and must be updated when a rule changes. That effort is what makes them trustworthy.
