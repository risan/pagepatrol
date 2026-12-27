export const LOGIN_URL = '/dashboard/api/login';

export class ApiError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
  }
}

interface ApiRequest {
  method?: 'POST' | 'PATCH' | 'DELETE';
  json?: object;
  signal?: AbortSignal;
}

let openLogin = () => {};

/** Set by the router, which itself needs pages that use this file. */
export function onLoggedOut(handler: () => void): void {
  openLogin = handler;
}

export async function api<T>(url: string, { method, json, signal }: ApiRequest = {}): Promise<T> {
  let response: Response;

  try {
    response = await fetch(url, {
      method,
      signal,
      credentials: 'same-origin',
      headers: { Accept: 'application/json', ...(json && { 'Content-Type': 'application/json' }) },
      body: json && JSON.stringify(json),
    });
  } catch {
    throw new ApiError(0, 'Could not reach the server. Check your connection and try again.');
  }

  const body: unknown = await response.json().catch(() => null);

  if (response.status === 401 && url !== LOGIN_URL) {
    openLogin();
    throw new ApiError(401, 'Log in to continue.');
  }

  if (!response.ok) {
    const message = (body as { error?: string } | null)?.error;
    throw new ApiError(
      response.status,
      message || `Something went wrong (error ${response.status}). Reload the page to try again.`,
    );
  }

  if (!body) {
    throw new ApiError(response.status, 'The server sent an answer that this page cannot read. Reload the page.');
  }

  return body as T;
}

export function errorText(error: unknown, fallback = 'Something went wrong. Try again.'): string {
  return error instanceof Error ? error.message : fallback;
}
