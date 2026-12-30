// Minimal browser-fetch client for remote Papyrion server auth/project
// discovery (used by ConnectRemoteModal). Sync transfers themselves happen
// in Rust via papyrion-sync; the server has permissive CORS.

export interface RemoteProjectInfo {
  id: string;
  name: string;
  ownerUserId: string;
  currentRev: number;
  createdAt: string;
  updatedAt?: string;
}

export interface RemoteUserProfile {
  id: string;
  username: string;
  createdAt: string;
}

export interface RemoteLoginResponse {
  token: string;
  user: RemoteUserProfile;
  expiresAt: string;
}

export function normalizeServerUrl(serverUrl: string): string {
  return serverUrl.trim().replace(/\/+$/, '');
}

async function errorFromResponse(response: Response): Promise<string> {
  try {
    const data: unknown = await response.json();
    if (typeof data === 'object' && data !== null && 'message' in data) {
      const message = (data as { message?: unknown }).message;
      if (typeof message === 'string' && message.trim().length > 0) {
        return message;
      }
    }
  } catch {
    // Non-JSON error body; fall back to the HTTP status below.
  }
  return `Request failed with HTTP ${response.status}`;
}

async function requestJson<T>(url: string, init: RequestInit): Promise<T> {
  const response = await fetch(url, init);
  if (!response.ok) {
    throw new Error(await errorFromResponse(response));
  }
  return (await response.json()) as T;
}

export async function loginRemote(
  serverUrl: string,
  username: string,
  password: string,
): Promise<RemoteLoginResponse> {
  const base = normalizeServerUrl(serverUrl);
  return requestJson<RemoteLoginResponse>(`${base}/api/v1/auth/login`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ username: username.trim(), password }),
  });
}

export async function listRemoteProjects(
  serverUrl: string,
  token: string,
): Promise<RemoteProjectInfo[]> {
  const base = normalizeServerUrl(serverUrl);
  return requestJson<RemoteProjectInfo[]>(`${base}/api/v1/projects`, {
    method: 'GET',
    headers: { Authorization: `Bearer ${token.trim()}` },
  });
}

export async function createRemoteProject(
  serverUrl: string,
  token: string,
  name: string,
): Promise<RemoteProjectInfo> {
  const base = normalizeServerUrl(serverUrl);
  return requestJson<RemoteProjectInfo>(`${base}/api/v1/projects`, {
    method: 'POST',
    headers: {
      'Content-Type': 'application/json',
      Authorization: `Bearer ${token.trim()}`,
    },
    body: JSON.stringify({ name: name.trim() }),
  });
}
