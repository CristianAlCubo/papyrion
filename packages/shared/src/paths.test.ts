import { describe, expect, it } from 'vitest';
import {
  basename,
  computeRelativeMarkdownLink,
  dirname,
  joinRelPaths,
  normalizeRelPath,
  stem,
} from './paths';

describe('paths helpers', () => {
  it('normalizes backslashes and collapses duplicate slashes', () => {
    expect(normalizeRelPath('Notes\\Arch.md')).toBe('Notes/Arch.md');
    expect(normalizeRelPath('Notes//Sub///Arch.md')).toBe('Notes/Sub/Arch.md');
    expect(normalizeRelPath('Notes/Sub/')).toBe('Notes/Sub');
  });

  it('rejects path traversal segments', () => {
    expect(() => normalizeRelPath('../secret.md')).toThrow();
    expect(() => normalizeRelPath('Notes/../../secret.md')).toThrow();
    expect(() => normalizeRelPath('')).toThrow();
  });

  it('computes dirname, basename and stem', () => {
    expect(dirname('Notes/Sub/A.md')).toBe('Notes/Sub');
    expect(dirname('README.md')).toBe('');
    expect(basename('Notes/Sub/A.md')).toBe('A.md');
    expect(stem('Notes/Sub/A.md')).toBe('A');
    expect(stem('README')).toBe('README');
  });

  it('computes relative markdown links', () => {
    expect(computeRelativeMarkdownLink('Notes/Sub/A.md', 'Assets/Images/pic.png')).toBe(
      '../../Assets/Images/pic.png'
    );
    expect(computeRelativeMarkdownLink('Notes/A.md', 'Notes/B.md')).toBe('./B.md');
    expect(computeRelativeMarkdownLink('README.md', 'Notes/A.md')).toBe('./Notes/A.md');
    expect(computeRelativeMarkdownLink('Notes/A.md', 'Assets/Videos/demo.mp4')).toBe(
      '../Assets/Videos/demo.mp4'
    );
  });

  it('joins relative paths', () => {
    expect(joinRelPaths('Notes', 'Sub', 'A.md')).toBe('Notes/Sub/A.md');
    expect(joinRelPaths('', 'A.md')).toBe('A.md');
  });
});
