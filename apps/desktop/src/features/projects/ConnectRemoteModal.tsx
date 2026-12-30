import { useEffect, useState } from 'react';
import type { FormEvent } from 'react';
import { CloudDownload } from 'lucide-react';
import { Button, Input, Modal, Select } from '@papyrion/ui';
import { errorMessage, isTauriRuntime } from '../../lib/transport';
import { pickDirectory } from '../../lib/dialogs';
import {
  createRemoteProject,
  listRemoteProjects,
  loginRemote,
  normalizeServerUrl,
} from '../../lib/remoteServer';
import type { RemoteProjectInfo } from '../../lib/remoteServer';
import { useSyncStore } from '../../stores/useSyncStore';

export interface ConnectRemoteModalProps {
  open: boolean;
  onClose: () => void;
}

type AuthMode = 'login' | 'token';

export function ConnectRemoteModal({ open, onClose }: ConnectRemoteModalProps) {
  const connectRemoteProject = useSyncStore((s) => s.connectRemoteProject);

  const [authMode, setAuthMode] = useState<AuthMode>('login');
  const [serverUrl, setServerUrl] = useState('');
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [token, setToken] = useState('');
  const [remoteProjects, setRemoteProjects] = useState<RemoteProjectInfo[]>([]);
  const [selectedRemoteId, setSelectedRemoteId] = useState('');
  const [newProjectName, setNewProjectName] = useState('');
  const [localCachePath, setLocalCachePath] = useState('');
  const [loadingProjects, setLoadingProjects] = useState(false);
  const [creating, setCreating] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [browseHint, setBrowseHint] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setAuthMode('login');
    setServerUrl('');
    setUsername('');
    setPassword('');
    setToken('');
    setRemoteProjects([]);
    setSelectedRemoteId('');
    setNewProjectName('');
    setLocalCachePath('');
    setLoadingProjects(false);
    setCreating(false);
    setBusy(false);
    setError(null);
    setNotice(null);
    setBrowseHint(null);
  }, [open]);

  const refreshProjectList = async (base: string, authToken: string) => {
    const list = await listRemoteProjects(base, authToken);
    setRemoteProjects(list);
    setSelectedRemoteId((previous) =>
      list.some((project) => project.id === previous) ? previous : list[0]?.id ?? '',
    );
  };

  const handleLoadProjects = async (event?: FormEvent) => {
    event?.preventDefault();
    if (loadingProjects || busy) return;
    setError(null);
    setNotice(null);
    const base = normalizeServerUrl(serverUrl);
    if (!base) {
      setError('Please enter the server URL.');
      return;
    }

    let effectiveToken = token.trim();
    if (authMode === 'login' && !effectiveToken) {
      if (!username.trim() || !password) {
        setError('Please enter your username and password.');
        return;
      }
    } else if (!effectiveToken) {
      setError('Please enter a bearer token.');
      return;
    }

    setLoadingProjects(true);
    try {
      if (authMode === 'login' && !effectiveToken) {
        const login = await loginRemote(base, username, password);
        effectiveToken = login.token;
        setToken(login.token);
        setPassword('');
        setNotice(`Signed in as ${login.user.username}.`);
      }
      await refreshProjectList(base, effectiveToken);
      setNotice((previous) => previous ?? 'Remote projects loaded.');
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setLoadingProjects(false);
    }
  };

  const handleCreateRemoteProject = async (event?: FormEvent) => {
    event?.preventDefault();
    if (creating || busy || loadingProjects) return;
    setError(null);
    setNotice(null);
    const base = normalizeServerUrl(serverUrl);
    const effectiveToken = token.trim();
    if (!base) {
      setError('Please enter the server URL.');
      return;
    }
    if (!effectiveToken) {
      setError('Sign in or enter a bearer token before creating a remote project.');
      return;
    }
    const name = newProjectName.trim();
    if (!name) {
      setError('Please enter a name for the new remote project.');
      return;
    }
    setCreating(true);
    try {
      const created = await createRemoteProject(base, effectiveToken, name);
      setNewProjectName('');
      const list = await listRemoteProjects(base, effectiveToken);
      const merged = list.some((project) => project.id === created.id)
        ? list
        : [...list, created];
      setRemoteProjects(merged);
      setSelectedRemoteId(created.id);
      setNotice(`Created remote project “${created.name}”.`);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setCreating(false);
    }
  };

  const browseCacheFolder = async () => {
    setBrowseHint(null);
    const selected = await pickDirectory('Choose a local cache folder for the remote project');
    if (selected) {
      setLocalCachePath(selected);
    } else if (!isTauriRuntime()) {
      setBrowseHint(
        'The native folder picker is available in the desktop app — enter a folder path manually.',
      );
    }
  };

  const handleConnect = async (event?: FormEvent) => {
    event?.preventDefault();
    if (busy) return;
    setError(null);
    setNotice(null);
    const base = normalizeServerUrl(serverUrl);
    const effectiveToken = token.trim();
    if (!base) {
      setError('Please enter the server URL.');
      return;
    }
    if (!effectiveToken) {
      setError('Sign in or enter a bearer token first.');
      return;
    }
    if (!selectedRemoteId) {
      setError('Select a remote project to connect.');
      return;
    }
    if (!localCachePath.trim()) {
      setError('Choose a local cache folder for the remote working copy.');
      return;
    }
    setBusy(true);
    try {
      await connectRemoteProject({
        serverUrl: base,
        token: effectiveToken,
        remoteProjectId: selectedRemoteId,
        localCachePath: localCachePath.trim(),
      });
      onClose();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const loadingLabel = loadingProjects
    ? 'Loading…'
    : authMode === 'login'
      ? token
        ? 'Refresh Projects'
        : 'Log In & List Projects'
      : 'Load Projects';

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Connect Remote Project"
      size="lg"
      dismissible={!busy && !creating && !loadingProjects}
      footer={
        <>
          <Button
            variant="ghost"
            onClick={onClose}
            disabled={busy || creating || loadingProjects}
          >
            Cancel
          </Button>
          <Button
            variant="primary"
            leftIcon={<CloudDownload size={14} strokeWidth={1.6} />}
            disabled={busy || creating || loadingProjects}
            onClick={() => void handleConnect()}
          >
            {busy ? 'Connecting…' : 'Connect'}
          </Button>
        </>
      }
    >
      <div className="pyr-connect">
        <form onSubmit={(event) => void handleLoadProjects(event)}>
          <div className="pyr-field">
            <label className="pyr-field__label" htmlFor="remote-server-url">
              Server URL
            </label>
            <Input
              id="remote-server-url"
              value={serverUrl}
              placeholder="https://notes.example.com"
              autoFocus
              onChange={(event) => setServerUrl(event.target.value)}
            />
          </div>

          <div className="pyr-field">
            <span className="pyr-field__label">Authentication</span>
            <div className="pyr-seg-toggle" role="group" aria-label="Authentication mode">
              <button
                type="button"
                className={`pyr-seg-toggle__btn${authMode === 'login' ? ' pyr-seg-toggle__btn--active' : ''}`}
                aria-pressed={authMode === 'login'}
                onClick={() => setAuthMode('login')}
              >
                Login
              </button>
              <button
                type="button"
                className={`pyr-seg-toggle__btn${authMode === 'token' ? ' pyr-seg-toggle__btn--active' : ''}`}
                aria-pressed={authMode === 'token'}
                onClick={() => setAuthMode('token')}
              >
                Bearer Token
              </button>
            </div>
          </div>

          {authMode === 'login' ? (
            <div className="pyr-export__row">
              <div className="pyr-field">
                <label className="pyr-field__label" htmlFor="remote-username">
                  Username
                </label>
                <Input
                  id="remote-username"
                  value={username}
                  autoComplete="username"
                  onChange={(event) => setUsername(event.target.value)}
                />
              </div>
              <div className="pyr-field">
                <label className="pyr-field__label" htmlFor="remote-password">
                  Password
                </label>
                <Input
                  id="remote-password"
                  type="password"
                  value={password}
                  autoComplete="current-password"
                  onChange={(event) => setPassword(event.target.value)}
                />
              </div>
            </div>
          ) : (
            <div className="pyr-field">
              <label className="pyr-field__label" htmlFor="remote-bearer-token">
                Bearer token
              </label>
              <Input
                id="remote-bearer-token"
                type="password"
                value={token}
                placeholder="Paste a Papyrion server bearer token"
                onChange={(event) => setToken(event.target.value)}
              />
            </div>
          )}

          <div className="pyr-connect__load-row">
            <Button
              type="submit"
              variant="secondary"
              disabled={loadingProjects || busy}
            >
              {loadingLabel}
            </Button>
            {notice ? <span className="pyr-connect__notice">{notice}</span> : null}
          </div>
        </form>

        <div className="pyr-field">
          <label className="pyr-field__label" htmlFor="remote-project-select">
            Remote project
          </label>
          <Select
            id="remote-project-select"
            value={selectedRemoteId}
            disabled={remoteProjects.length === 0}
            onChange={(event) => setSelectedRemoteId(event.target.value)}
          >
            {remoteProjects.length === 0 ? (
              <option value="">No remote projects loaded yet</option>
            ) : (
              remoteProjects.map((project) => (
                <option key={project.id} value={project.id}>
                  {project.name} (rev {project.currentRev})
                </option>
              ))
            )}
          </Select>
        </div>

        <form
          className="pyr-connect__create-row"
          onSubmit={(event) => void handleCreateRemoteProject(event)}
        >
          <div className="pyr-field">
            <label className="pyr-field__label" htmlFor="remote-new-project-name">
              New remote project name
            </label>
            <div className="pyr-input-row">
              <Input
                id="remote-new-project-name"
                value={newProjectName}
                placeholder="Team Knowledge Base"
                onChange={(event) => setNewProjectName(event.target.value)}
              />
              <Button
                type="submit"
                variant="secondary"
                disabled={creating || busy || loadingProjects}
              >
                {creating ? 'Creating…' : 'Create Remote Project'}
              </Button>
            </div>
          </div>
        </form>

        <div className="pyr-field">
          <label className="pyr-field__label" htmlFor="remote-cache-path">
            Local cache folder
          </label>
          <div className="pyr-input-row">
            <Input
              id="remote-cache-path"
              value={localCachePath}
              placeholder="/home/user/Papyrion/RemoteProject"
              onChange={(event) => setLocalCachePath(event.target.value)}
            />
            <Button variant="secondary" onClick={() => void browseCacheFolder()}>
              Browse…
            </Button>
          </div>
          <span className="pyr-field__hint">
            The remote project will be mirrored into this local folder so you can edit offline.
          </span>
          {browseHint ? <span className="pyr-field__hint">{browseHint}</span> : null}
        </div>

        <p className="pyr-field__hint">
          Auth tokens are stored in the app config directory (never inside project folders).
        </p>

        {error ? (
          <p className="pyr-field__error" role="alert">
            {error}
          </p>
        ) : null}
      </div>
    </Modal>
  );
}
