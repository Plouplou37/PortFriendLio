import { screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { MINUS_SIGN } from '@/shared/lib/format';
import { renderWithIntl } from '@/shared/lib/testing';

import { Change } from './change';

function renderChange(value: string, locale: 'fr' | 'en' = 'fr') {
  const { container } = renderWithIntl(<Change value={value} />, { locale });
  return container.firstElementChild as HTMLElement;
}

// French puts a no-break space before %: U+00A0 or U+202F, depending on the ICU version.
const NBSP = '[\u00a0\u202f]';

describe('<Change>', () => {
  it('shows a gain with an up arrow, a plus sign and the gain colour', () => {
    const change = renderChange('0.064');
    expect(change).toHaveAttribute('data-direction', 'gain');
    expect(change).toHaveClass('text-gain');
    expect(change.textContent).toMatch(new RegExp(`^▲En hausse \\+6,4${NBSP}%$`));
  });

  it('shows a loss with a down arrow, a true minus sign and the loss colour', () => {
    const change = renderChange('-0.023');
    expect(change).toHaveAttribute('data-direction', 'loss');
    expect(change).toHaveClass('text-loss');
    expect(change.textContent).toContain('▼');
    expect(change.textContent).toContain(`${MINUS_SIGN}2,3`);
    expect(change.textContent).not.toContain('-');
  });

  it('shows no change without an arrow, a sign or a performance colour', () => {
    const change = renderChange('0');
    expect(change).toHaveAttribute('data-direction', 'flat');
    expect(change).toHaveClass('text-muted-foreground');
    expect(change).not.toHaveClass('text-gain');
    expect(change).not.toHaveClass('text-loss');
    expect(change.textContent).not.toMatch(/[▲▼+−-]/);
  });

  it('hides the arrow from screen readers and says the direction in words', () => {
    renderChange('-0.023', 'en');
    expect(screen.getByText('▼')).toHaveAttribute('aria-hidden', 'true');
    expect(screen.getByText(/Down/)).toHaveClass('sr-only');
  });

  it('never relies on colour alone: the direction is in the text', () => {
    for (const value of ['0.064', '-0.023']) {
      const { container, unmount } = renderWithIntl(<Change value={value} />, { locale: 'en' });
      expect(container.textContent).toMatch(/^[▲▼](Up|Down) [+−]/);
      unmount();
    }
  });
});
