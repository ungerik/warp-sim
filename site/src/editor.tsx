import { StrictMode } from 'react';

import { SpacetimeEditor } from './components/SpacetimeEditor';
import { mount } from './mount';
import './page.css';
import './editor.css';

const preset = new URLSearchParams(location.search).get('preset') ?? 'kerr';
mount(
  'editor.html',
  <StrictMode>
    <SpacetimeEditor initialPresetKey={preset} />
  </StrictMode>,
);
