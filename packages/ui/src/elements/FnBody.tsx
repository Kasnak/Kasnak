// ui-elements (function panel): the body layout shared by Add frame, the monogram designer and Save
// as element — settings in a `k-fn-section`, the Cancel / apply buttons in `k-inline-actions`
// (the function panel's header has the title, collapse and ✕).

import type { ReactNode } from 'react';

export function FnBody({ children, actions, className }: { children: ReactNode; actions: ReactNode; className?: string }) {
  return (
    <div className={`k-el-fn${className ? ` ${className}` : ''}`}>
      <div className="k-fn-section">{children}</div>
      <div className="k-fn-section k-el-fn-actions">
        <div className="k-inline-actions">{actions}</div>
      </div>
    </div>
  );
}
