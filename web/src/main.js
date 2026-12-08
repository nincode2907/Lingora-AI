import { mount } from 'svelte';
import brand from '../../assets/brand/brand.json';
import App from './App.svelte';
import './app.css';

// Màu lấy từ brand.json, không gõ lại trong CSS.
const root = document.documentElement;
root.style.setProperty('--theme', brand.colors.theme);
root.style.setProperty('--accent', brand.colors.accent);
root.style.setProperty('--bg', brand.colors.background);

mount(App, { target: document.getElementById('app') });

if ('serviceWorker' in navigator && import.meta.env.PROD) {
  window.addEventListener('load', () => {
    navigator.serviceWorker.register('/sw.js').catch((err) => {
      console.warn('Không đăng ký được service worker', err);
    });
  });
}
