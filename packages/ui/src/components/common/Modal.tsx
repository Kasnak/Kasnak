// Modal dialog built on Radix Dialog (focus trap, Esc, aria wiring).

import type { ReactNode } from 'react';
import * as Dialog from '@radix-ui/react-dialog';
import { X } from 'lucide-react';
import { useTranslation } from 'react-i18next';

export interface ModalProps {
  open: boolean;
  onClose: () => void;
  title: string;
  description?: string;
  children: ReactNode;
  footer?: ReactNode;
  /** full: covers the window (Final look). */
  size?: 'sm' | 'md' | 'lg' | 'full';
  /** Prevent closing by Esc / outside click (e.g. while busy). */
  locked?: boolean;
  hideClose?: boolean;
  className?: string;
  /** false: a click outside does not close it (the welcome, UX F12). Default true. */
  outsideClose?: boolean;
}

export function Modal({ open, onClose, title, description, children, footer, size = 'md', locked, hideClose, className, outsideClose = true }: ModalProps) {
  const { t } = useTranslation();
  return (
    <Dialog.Root
      open={open}
      onOpenChange={(o) => {
        if (!o && !locked) onClose();
      }}
    >
      <Dialog.Portal>
        <Dialog.Overlay className="k-modal-overlay" />
        <Dialog.Content
          className={`k-modal k-modal-${size}${className ? ` ${className}` : ''}`}
          aria-describedby={description ? undefined : undefined}
          onPointerDownOutside={(e) => (locked || !outsideClose) && e.preventDefault()}
          onInteractOutside={(e) => (locked || !outsideClose) && e.preventDefault()}
          onEscapeKeyDown={(e) => locked && e.preventDefault()}
        >
          <header className="k-modal-header">
            <Dialog.Title className="k-modal-title">{title}</Dialog.Title>
            {!hideClose && (
              <Dialog.Close asChild>
                <button type="button" className="k-icon-btn k-modal-close" aria-label={t('common.close')} disabled={locked}>
                  <X size={16} />
                </button>
              </Dialog.Close>
            )}
          </header>
          {description ? (
            <Dialog.Description className="k-modal-description">{description}</Dialog.Description>
          ) : (
            <Dialog.Description className="k-sr-only">{title}</Dialog.Description>
          )}
          <div className="k-modal-body">{children}</div>
          {footer && <footer className="k-modal-footer">{footer}</footer>}
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
