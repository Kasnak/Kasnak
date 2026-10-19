// Dialogs of the lettering features (store `dialog` kind 'lettering', rendered by DialogHost).

import type { LetteringView } from './state';
import { RosterPanel } from './RosterPanel';
import { FontWizard } from './FontWizard';

export function LetteringDialog({ view, onClose }: { view: LetteringView; onClose: () => void }) {
  switch (view.id) {
    case 'roster':
      return <RosterPanel onClose={onClose} />;
    case 'fontWizard':
      return <FontWizard onClose={onClose} />;
  }
}
