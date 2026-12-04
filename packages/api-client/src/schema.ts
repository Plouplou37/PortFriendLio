/**
 * Generated from openapi.json by scripts/generate.mjs. Do not edit by hand:
 * run `pnpm --filter @portfriendlio/api-client generate` instead.
 */

export interface paths {
  '/api/health': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    /** The api process is up. Says nothing about its dependencies. */
    get: operations['live'];
    put?: never;
    post?: never;
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
  '/api/health/ready': {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    /** The api can serve traffic: Postgres answers. */
    get: operations['ready'];
    put?: never;
    post?: never;
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
}
export type webhooks = Record<string, never>;
export interface components {
  schemas: {
    /**
     * @description Body of every error response: a stable, machine-readable code and nothing else, so
     *     errors never echo input or internals.
     */
    ErrorBody: {
      /**
       * @description Snake-case error code, e.g. `not_found`.
       * @example not_found
       */
      error: string;
    };
    /** @description Liveness payload: `{"status":"ok","service":"api","version":"0.1.0"}`. */
    Health: {
      /**
       * @description Service name.
       * @example api
       */
      service: string;
      /**
       * @description Always `ok`: answering at all is the signal.
       * @example ok
       */
      status: string;
      /**
       * @description Semantic version of the running build.
       * @example 0.1.0
       */
      version: string;
    };
    /** @description Readiness payload. */
    Readiness: {
      /**
       * @description `ok` or `unreachable`.
       * @example ok
       */
      database: string;
      /**
       * @description `ready` when the api can serve traffic, `unavailable` otherwise.
       * @example ready
       */
      status: string;
    };
  };
  responses: never;
  parameters: never;
  requestBodies: never;
  headers: never;
  pathItems: never;
}
export type $defs = Record<string, never>;
export interface operations {
  live: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description The api process is up */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['Health'];
        };
      };
    };
  };
  ready: {
    parameters: {
      query?: never;
      header?: never;
      path?: never;
      cookie?: never;
    };
    requestBody?: never;
    responses: {
      /** @description Postgres is reachable */
      200: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['Readiness'];
        };
      };
      /** @description Postgres is unreachable */
      503: {
        headers: {
          [name: string]: unknown;
        };
        content: {
          'application/json': components['schemas']['Readiness'];
        };
      };
    };
  };
}
