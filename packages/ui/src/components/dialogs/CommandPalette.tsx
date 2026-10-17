// Command palette (Ctrl/Cmd+K): fuzzy-ish search over every action.

import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Dialog from '@radix-ui/react-dialog';
import { Search } from 'lucide-react';
import { useAppStore, useController } from '../../app/context';
import { useActions } from '../../app/useActions';
import { formatCombo } from '../../app/actions';

/** Normalise for matching: lower case, Turkish-aware, no diacritics. */
function norm(s: string): string {
  return s
    .toLocaleLowerCase('tr')
    .replace(/ı/g, 'i')
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '');
}

export function CommandPalette({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const store = useAppStore();
  const actions = useActions();
  const [q, setQ] = useState('');
  const [active, setActive] = useState(0);
  const state = store.getState();
  const items = useMemo(() => {
    const words = norm(q).split(/\s+/).filter(Boolean);
    return actions
      .filter((a) => (a.enabled ? a.enabled(state) : true))
      .map((a) => ({ a, label: a.dynamicLabel ? a.dynamicLabel(state) : t(a.label), group: t(`menu.${a.group}`) }))
      .filter((x) => {
        // Synonyms per action ("lettering", "name", "hoop"…), UX F35.
        const hay = norm(`${x.label} ${x.group} ${t(`keywords.${x.a.id.replace(/\./g, '_')}`, { defaultValue: '' })}`);
        return words.every((w) => hay.includes(w));
      })
      .slice(0, 40);
  }, [q, actions, state, t]);

  const run = (i: number) => {
    const item = items[i];
    if (!item) return;
    c.closeDialog();
    // let the dialog close (focus restore) before running
    setTimeout(() => item.a.run(), 0);
  };

  return (
    <Dialog.Root open onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Overlay className="k-modal-overlay light" />
        <Dialog.Content className="k-palette" aria-label={t('help.commandPalette')}>
          <Dialog.Title className="k-sr-only">{t('help.commandPalette')}</Dialog.Title>
          <Dialog.Description className="k-sr-only">{t('palette.searchHint')}</Dialog.Description>
          <div className="k-palette-search">
            <Search size={16} aria-hidden />
            <input
              autoFocus
              value={q}
              placeholder={t('palette.searchHint')}
              aria-label={t('palette.searchHint')}
              aria-controls="k-palette-list"
              aria-activedescendant={items[active] ? `k-cmd-${items[active].a.id}` : undefined}
              onChange={(e) => {
                setQ(e.target.value);
                setActive(0);
              }}
              onKeyDown={(e) => {
                if (e.key === 'ArrowDown') {
                  e.preventDefault();
                  setActive((a) => Math.min(items.length - 1, a + 1));
                } else if (e.key === 'ArrowUp') {
                  e.preventDefault();
                  setActive((a) => Math.max(0, a - 1));
                } else if (e.key === 'Enter') {
                  e.preventDefault();
                  run(active);
                }
              }}
            />
          </div>
          <ul className="k-palette-list" id="k-palette-list" role="listbox">
            {items.length === 0 && <li className="k-palette-empty">{t('palette.noResults')}</li>}
            {items.map((x, i) => {
              const Icon = x.a.icon;
              return (
                <li
                  key={x.a.id}
                  id={`k-cmd-${x.a.id}`}
                  role="option"
                  aria-selected={i === active}
                  className={`k-palette-item${i === active ? ' active' : ''}`}
                  onMouseEnter={() => setActive(i)}
                  onClick={() => run(i)}
                >
                  <span className="k-menu-icon">{Icon && <Icon size={15} aria-hidden />}</span>
                  <span className="k-menu-label">{x.label}</span>
                  <span className="k-palette-group">{x.group}</span>
                  {x.a.keys?.[0] && <kbd className="k-kbd">{formatCombo(x.a.keys[0])}</kbd>}
                </li>
              );
            })}
          </ul>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
