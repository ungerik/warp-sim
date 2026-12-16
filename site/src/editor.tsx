import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { SpacetimeEditor } from './components/SpacetimeEditor';
import './page.css';
import './editor.css';

const preset = new URLSearchParams(location.search).get('preset') ?? 'kerr';
const root = document.getElementById('root');
if (!root) throw new Error('editor.html has no #root');
createRoot(root).render(
  <StrictMode>
    <SpacetimeEditor initialPresetKey={preset} />
  </StrictMode>,
);
