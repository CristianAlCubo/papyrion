import { describe, expect, it } from 'vitest';
import { fireEvent, render, screen } from '@testing-library/react';
import { MediaRenderer, parseVideoEmbed, resolveLocalMediaUrl } from './MediaRenderer';

describe('MediaRenderer', () => {
  it('parses YouTube and Vimeo URLs into allowlisted privacy-enhanced embeds', () => {
    expect(parseVideoEmbed('https://www.youtube.com/watch?v=dQw4w9WgXcQ')).toEqual({
      provider: 'youtube',
      embedUrl: 'https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ',
    });
    expect(parseVideoEmbed('https://youtu.be/dQw4w9WgXcQ')).toEqual({
      provider: 'youtube',
      embedUrl: 'https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ',
    });
    expect(parseVideoEmbed('https://vimeo.com/76979871')).toEqual({
      provider: 'vimeo',
      embedUrl: 'https://player.vimeo.com/video/76979871',
    });
    expect(parseVideoEmbed('https://example.com/watch?v=123')).toBeNull();
  });

  it('renders YouTube iframe with privacy-enhanced URL and sandbox', () => {
    const { container } = render(
      <MediaRenderer
        src="https://www.youtube.com/watch?v=dQw4w9WgXcQ"
        alt="Demo video"
        projectId="p1"
        docPath="Notes/A.md"
      />,
    );
    const iframe = container.querySelector('iframe');
    expect(iframe).not.toBeNull();
    expect(iframe?.getAttribute('src')).toBe(
      'https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ',
    );
    expect(iframe?.getAttribute('sandbox')).toBe(
      'allow-scripts allow-same-origin allow-presentation',
    );
    expect(screen.getByTitle('Demo video')).toBe(iframe);
  });

  it('renders Vimeo iframe with allowlisted player URL', () => {
    const { container } = render(
      <MediaRenderer
        src="https://vimeo.com/76979871"
        projectId="p1"
        docPath="Notes/A.md"
      />,
    );
    const iframe = container.querySelector('iframe');
    expect(iframe?.getAttribute('src')).toBe('https://player.vimeo.com/video/76979871');
    expect(iframe?.getAttribute('sandbox')).toBe(
      'allow-scripts allow-same-origin allow-presentation',
    );
  });

  it('falls back unknown external URLs to a plain anchor without iframe', () => {
    const { container } = render(
      <MediaRenderer
        src="https://example.com/some/page"
        alt="External page"
        projectId="p1"
        docPath="Notes/A.md"
      />,
    );
    expect(container.querySelector('iframe')).toBeNull();
    const link = screen.getByRole('link', { name: 'External page' });
    expect(link).toHaveAttribute('href', 'https://example.com/some/page');
    expect(link).toHaveAttribute('target', '_blank');
    expect(link).toHaveAttribute('rel', 'noopener noreferrer');
  });

  it('resolves relative image, video and audio paths to papyrion-asset URLs', () => {
    expect(resolveLocalMediaUrl('../Assets/Images/diagram.png', 'proj-1', 'Notes/Doc.md')).toBe(
      'papyrion-asset://localhost/proj-1/Assets/Images/diagram.png',
    );
    expect(resolveLocalMediaUrl('../../../../etc/passwd', 'proj-1', 'Notes/Doc.md')).toBeNull();

    const image = render(
      <MediaRenderer
        src="../Assets/Images/diagram%20one.png"
        alt="Diagram"
        projectId="proj-1"
        docPath="Notes/Doc.md"
      />,
    );
    const img = image.container.querySelector('img');
    expect(img?.getAttribute('src')).toBe(
      'papyrion-asset://localhost/proj-1/Assets/Images/diagram%20one.png',
    );
    image.unmount();

    const video = render(
      <MediaRenderer
        src="../Assets/Videos/clip.mp4"
        projectId="proj-1"
        docPath="Notes/Doc.md"
      />,
    );
    const videoEl = video.container.querySelector('video');
    expect(videoEl?.getAttribute('src')).toBe(
      'papyrion-asset://localhost/proj-1/Assets/Videos/clip.mp4',
    );
    expect(videoEl).toHaveAttribute('controls');
    expect(videoEl).toHaveAttribute('preload', 'metadata');
    video.unmount();

    const audio = render(
      <MediaRenderer
        src="../Assets/Audio/voice.mp3"
        projectId="proj-1"
        docPath="Notes/Doc.md"
      />,
    );
    const audioEl = audio.container.querySelector('audio');
    expect(audioEl?.getAttribute('src')).toBe(
      'papyrion-asset://localhost/proj-1/Assets/Audio/voice.mp3',
    );
    expect(audioEl).toHaveAttribute('controls');
  });

  it('shows a broken placeholder when an image fails to load', () => {
    const { container } = render(
      <MediaRenderer
        src="../Assets/Images/missing.png"
        alt="Missing"
        projectId="proj-1"
        docPath="Notes/Doc.md"
      />,
    );
    const img = container.querySelector('img');
    expect(img).not.toBeNull();
    if (img) fireEvent.error(img);
    expect(screen.getByText(/Image unavailable: Missing/)).toBeInTheDocument();
  });
});
