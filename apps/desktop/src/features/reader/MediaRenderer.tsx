import { useEffect, useState } from 'react';
import { AlertTriangle, X } from 'lucide-react';
import { detectMediaKind, isExternalUrl, resolveProjectPath } from '../../lib/pathUtils';
import type { MediaKind } from '../../lib/pathUtils';

export function buildPapyrionAssetUrl(projectId: string, relPath: string): string {
  const encodedPath = relPath
    .split('/')
    .map((segment) => encodeURIComponent(segment))
    .join('/');
  return `papyrion-asset://localhost/${encodeURIComponent(projectId)}/${encodedPath}`;
}

/**
 * Converts a relative asset path (e.g. `../Assets/Images/diagram.png`) into a
 * `papyrion-asset://` URL confined to the project root. Returns null when the
 * path escapes the project or no project id is available.
 */
export function resolveLocalMediaUrl(
  src: string,
  projectId: string | null,
  docPath: string | null,
  rootRelative = false,
): string | null {
  const trimmed = src.trim();
  if (!trimmed) return null;
  if (trimmed.startsWith('papyrion-asset://')) return trimmed;
  if (/^data:image\//i.test(trimmed)) return trimmed;
  if (isExternalUrl(trimmed)) return null;
  if (!projectId) return null;
  const rel = resolveProjectPath(docPath, trimmed, { rootRelative });
  if (!rel) return null;
  return buildPapyrionAssetUrl(projectId, rel);
}

export interface VideoEmbedInfo {
  provider: 'youtube' | 'vimeo';
  embedUrl: string;
}

/** Strict allowlist parser for external video embeds (YouTube & Vimeo only). */
export function parseVideoEmbed(raw: string): VideoEmbedInfo | null {
  let url: URL;
  try {
    url = new URL(raw.trim());
  } catch {
    return null;
  }
  if (url.protocol !== 'https:' && url.protocol !== 'http:') return null;
  const host = url.hostname.toLowerCase().replace(/^www\./, '');

  if (host === 'youtu.be') {
    const id = url.pathname.replace(/^\/+/, '').split('/')[0] ?? '';
    if (/^[A-Za-z0-9_-]{6,}$/.test(id)) {
      return {
        provider: 'youtube',
        embedUrl: `https://www.youtube-nocookie.com/embed/${id}`,
      };
    }
    return null;
  }

  if (host === 'youtube.com' || host === 'm.youtube.com' || host === 'youtube-nocookie.com') {
    let id = '';
    if (url.pathname === '/watch') {
      id = url.searchParams.get('v') ?? '';
    } else {
      const match = url.pathname.match(/^\/embed\/([A-Za-z0-9_-]+)/);
      id = match?.[1] ?? '';
    }
    if (/^[A-Za-z0-9_-]{6,}$/.test(id)) {
      return {
        provider: 'youtube',
        embedUrl: `https://www.youtube-nocookie.com/embed/${id}`,
      };
    }
    return null;
  }

  if (host === 'vimeo.com' || host === 'player.vimeo.com') {
    const match = url.pathname.match(/^\/(?:video\/)?(\d+)/);
    const id = match?.[1] ?? '';
    if (/^\d+$/.test(id)) {
      return {
        provider: 'vimeo',
        embedUrl: `https://player.vimeo.com/video/${id}`,
      };
    }
    return null;
  }

  return null;
}

export interface MediaRendererProps {
  src: string;
  alt?: string;
  title?: string;
  kind?: MediaKind | 'auto';
  projectId: string | null;
  docPath: string | null;
  /** When true, relative paths resolve from the project root (wikilink embeds). */
  rootRelative?: boolean;
}

function ExternalLink({ href, children }: { href: string; children: string }) {
  return (
    <a className="papyrion-media-link" href={href} target="_blank" rel="noopener noreferrer">
      {children}
    </a>
  );
}

export function MediaRenderer({
  src,
  alt,
  title,
  kind = 'auto',
  projectId,
  docPath,
  rootRelative = false,
}: MediaRendererProps) {
  const [lightboxOpen, setLightboxOpen] = useState(false);
  const [broken, setBroken] = useState(false);

  useEffect(() => {
    setBroken(false);
    setLightboxOpen(false);
  }, [src]);

  useEffect(() => {
    if (!lightboxOpen) return;
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setLightboxOpen(false);
    };
    window.addEventListener('keydown', handleKey);
    return () => window.removeEventListener('keydown', handleKey);
  }, [lightboxOpen]);

  const external = isExternalUrl(src);
  const resolvedKind: MediaKind = kind === 'auto' ? detectMediaKind(src) : kind;

  if (external) {
    const embed = parseVideoEmbed(src);
    if (embed && (resolvedKind === 'video' || resolvedKind === 'attachment')) {
      return (
        <div className="papyrion-media papyrion-media--video-embed">
          {title ? <div className="papyrion-media__caption">{title}</div> : null}
          <iframe
            className="papyrion-media__iframe"
            src={embed.embedUrl}
            title={title ?? alt ?? `${embed.provider} video`}
            sandbox="allow-scripts allow-same-origin allow-presentation"
            allowFullScreen
            loading="lazy"
            referrerPolicy="strict-origin-when-cross-origin"
          />
        </div>
      );
    }
    // Only known media file extensions render directly; arbitrary URLs become links.
    const extKind = detectMediaKind(src);
    if (extKind === 'image' && (kind === 'auto' || kind === 'image')) {
      return (
        <div className="papyrion-media papyrion-media--image">
          {broken ? (
            <div className="papyrion-media__broken" role="img" aria-label={alt ?? 'Broken image'}>
              <AlertTriangle size={16} strokeWidth={1.6} />
              <span>Image unavailable{alt ? `: ${alt}` : ''}</span>
            </div>
          ) : (
            <img
              src={src}
              alt={alt ?? ''}
              title={title}
              loading="lazy"
              className="papyrion-media__img"
              onClick={() => setLightboxOpen(true)}
              onError={() => setBroken(true)}
            />
          )}
          {lightboxOpen && !broken ? (
            <div
              className="papyrion-lightbox"
              role="dialog"
              aria-modal="true"
              aria-label={alt ?? 'Image preview'}
              onClick={() => setLightboxOpen(false)}
            >
              <button
                type="button"
                className="papyrion-lightbox__close"
                aria-label="Close image preview"
                onClick={() => setLightboxOpen(false)}
              >
                <X size={18} strokeWidth={1.6} />
              </button>
              <img src={src} alt={alt ?? ''} className="papyrion-lightbox__img" />
            </div>
          ) : null}
        </div>
      );
    }
    if (extKind === 'video' && (kind === 'auto' || kind === 'video')) {
      return (
        <div className="papyrion-media papyrion-media--video">
          <video controls preload="metadata" src={src} title={title ?? alt}>
            Your browser does not support embedded video.
          </video>
        </div>
      );
    }
    if (extKind === 'audio' && (kind === 'auto' || kind === 'audio')) {
      return (
        <div className="papyrion-media papyrion-media--audio">
          <span className="papyrion-media__audio-label">{title ?? alt ?? 'Audio'}</span>
          <audio controls preload="metadata" src={src}>
            Your browser does not support audio playback.
          </audio>
        </div>
      );
    }
    return <ExternalLink href={src}>{alt || title || src}</ExternalLink>;
  }

  const localUrl = resolveLocalMediaUrl(src, projectId, docPath, rootRelative);
  if (!localUrl) {
    return (
      <div className="papyrion-media__broken" role="img" aria-label={alt ?? 'Unavailable media'}>
        <AlertTriangle size={16} strokeWidth={1.6} />
        <span>Media path is outside the project or unavailable</span>
      </div>
    );
  }

  if (resolvedKind === 'image') {
    return (
      <div className="papyrion-media papyrion-media--image">
        {broken ? (
          <div className="papyrion-media__broken" role="img" aria-label={alt ?? 'Broken image'}>
            <AlertTriangle size={16} strokeWidth={1.6} />
            <span>Image unavailable{alt ? `: ${alt}` : ''}</span>
          </div>
        ) : (
          <img
            src={localUrl}
            alt={alt ?? ''}
            title={title}
            loading="lazy"
            className="papyrion-media__img"
            onClick={() => setLightboxOpen(true)}
            onError={() => setBroken(true)}
          />
        )}
        {lightboxOpen && !broken ? (
          <div
            className="papyrion-lightbox"
            role="dialog"
            aria-modal="true"
            aria-label={alt ?? 'Image preview'}
            onClick={() => setLightboxOpen(false)}
          >
            <button
              type="button"
              className="papyrion-lightbox__close"
              aria-label="Close image preview"
              onClick={() => setLightboxOpen(false)}
            >
              <X size={18} strokeWidth={1.6} />
            </button>
            <img src={localUrl} alt={alt ?? ''} className="papyrion-lightbox__img" />
          </div>
        ) : null}
      </div>
    );
  }

  if (resolvedKind === 'video') {
    return (
      <div className="papyrion-media papyrion-media--video">
        <video controls preload="metadata" src={localUrl} title={title ?? alt}>
          Your browser does not support embedded video.
        </video>
      </div>
    );
  }

  if (resolvedKind === 'audio') {
    return (
      <div className="papyrion-media papyrion-media--audio">
        <span className="papyrion-media__audio-label">{title ?? alt ?? 'Audio'}</span>
        <audio controls preload="metadata" src={localUrl}>
          Your browser does not support audio playback.
        </audio>
      </div>
    );
  }

  return (
    <a className="papyrion-media-link" href={localUrl}>
      {alt || title || src}
    </a>
  );
}
