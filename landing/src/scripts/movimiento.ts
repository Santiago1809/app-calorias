import { gsap } from 'gsap';
import { Flip } from 'gsap/Flip';
import { ScrollTrigger } from 'gsap/ScrollTrigger';

gsap.registerPlugin(Flip, ScrollTrigger);

const n = (v: number) => {
  const r = Math.round(v);
  return r < 1000 ? `${r}` : `${Math.floor(r / 1000)}.${String(r % 1000).padStart(3, '0')}`;
};
const $ = <T extends HTMLElement>(s: string, el: ParentNode = document) => el.querySelector<T>(s);
const $$ = <T extends HTMLElement>(s: string, el: ParentNode = document) => [...el.querySelectorAll<T>(s)];

const QUIETO = '(prefers-reduced-motion: reduce)';
let mm: gsap.MatchMedia | undefined;

/** Tapped foods fly to the tray and are subtracted from the balance. Works with reduced motion too. */
function restar(hero: HTMLElement) {
  const meta = Number(hero.dataset.meta);
  const cifra = $('[data-saldo]', hero)!;
  const llevas = $('[data-llevas]', hero)!;
  const puestos = $$('.puesto', hero);
  const saldo = { v: meta };
  let gastado = 0;
  const inicial = 'kcal te quedan hoy. Toca un alimento para restarlo.';
  llevas.textContent = inicial;

  for (const boton of $$<HTMLButtonElement>('.pieza button', hero)) {
    const foto = $<HTMLImageElement>('.foto', boton)!;
    const casa = foto.parentElement!;
    boton.addEventListener('click', () => {
      const poner = boton.getAttribute('aria-pressed') !== 'true';
      const destino = poner ? puestos.find((p) => !p.firstElementChild) : casa;
      if (!destino) return;
      gsap.killTweensOf(foto);
      const estado = Flip.getState(foto);
      destino.append(foto);
      boton.setAttribute('aria-pressed', String(poner));
      const quieto = matchMedia(QUIETO).matches;
      if (!quieto) {
        Flip.from(estado, { duration: 0.75, ease: 'expo.out', scale: true, zIndex: 5, clearProps: 'transform,zIndex' });
      }

      gastado += Number(boton.dataset.kcal) * (poner ? 1 : -1);
      if (gastado) {
        llevas.innerHTML = `kcal te quedan. Llevas <b>${n(gastado)}</b> de ${n(meta)}`;
      } else {
        llevas.textContent = inicial;
      }
      gsap.to(saldo, {
        v: meta - gastado, duration: quieto ? 0 : 0.7, ease: 'power3.out', overwrite: true,
        onUpdate: () => { cifra.textContent = n(saldo.v); },
      });
    });
  }
}

/** Entrance: the pieces leave the centre, as if the plate came apart. Then depth on pointer and scroll. */
function desarmar(hero: HTMLElement, suelto: boolean) {
  const piezas = $$('.pieza', hero);
  const centro = hero.getBoundingClientRect();
  gsap.from(piezas, {
    x: (_, el) => centro.left + centro.width / 2 - (el.getBoundingClientRect().left + el.offsetWidth / 2),
    y: (_, el) => centro.top + centro.height * 0.5 - (el.getBoundingClientRect().top + el.offsetHeight / 2),
    rotation: (i) => (i % 2 ? 50 : -50),
    scale: 0.5, duration: 1.3, ease: 'expo.out', stagger: 0.045,
  });
  gsap.from($$('.rotulo', hero), { autoAlpha: 0, duration: 0.5, delay: 0.75, stagger: 0.045 });
  if (!suelto) return;

  const fondos = [0.9, 0.5, 0.35, 0.7, 1, 0.55];
  $$('.pieza button', hero).forEach((b, i) => {
    gsap.to(b, { y: -260 * fondos[i], ease: 'none', scrollTrigger: { trigger: hero, start: 'top top', end: 'bottom top', scrub: true } });
  });
  if (!matchMedia('(hover: hover)').matches) return;
  const capas = $$('.comida', hero).map((el, i) => ({
    x: gsap.quickTo(el, 'x', { duration: 0.9, ease: 'power3' }),
    y: gsap.quickTo(el, 'y', { duration: 0.9, ease: 'power3' }),
    f: fondos[i] * 26,
  }));
  const mover = (e: PointerEvent) => {
    const dx = e.clientX / innerWidth - 0.5;
    const dy = e.clientY / innerHeight - 0.5;
    for (const c of capas) { c.x(-dx * c.f); c.y(-dy * c.f); }
  };
  hero.addEventListener('pointermove', mover);
  return () => hero.removeEventListener('pointermove', mover);
}

/** Pinned scene: full-bleed plate, labels, then the photo shrinks into the real app screen. */
function escena(sec: HTMLElement, ancho: boolean) {
  sec.classList.add('viva');
  const marco = $('.marco', sec)!;
  const plato = $('.plato', sec)!;
  const pantalla = $('.pantalla', sec)!;
  const revisa = $('.v-revisa', sec)!;
  const editado = $('.v-editado', sec)!;
  const cifra = $('[data-marcador]', sec)!;
  const pasos = $$('.pasos li', sec);
  const antes = Number(sec.dataset.antes);
  const saldo = { v: antes };
  const unidad = $('[data-unidad]', sec)!;
  const suma = $('[data-suma]', sec)!;
  const total = $$('.etiquetas b', sec).reduce((t, e) => t + Number(e.textContent), 0);
  const cuenta = { v: 0 };
  const pintar = () => {
    cifra.textContent = n(saldo.v);
    unidad.textContent = saldo.v === antes ? 'kcal tras el desayuno' : 'kcal te quedan';
  };
  pintar();

  const W = () => marco.clientWidth;
  const H = () => marco.clientHeight;
  // Square with all the labels: right half on wide screens, below the text on phones.
  const zona = () => {
    const y = $('.marcador', sec)!.getBoundingClientRect().bottom - marco.getBoundingClientRect().top + 18;
    return { y, h: H() - y - 34 };
  };
  const lado = () => (ancho ? Math.min(H() * 0.8, W() * 0.46) : Math.min(W() - 32, zona().h));
  const medir = () => {
    const z = zona();
    sec.style.setProperty('--zona-y', `${z.y}px`);
    sec.style.setProperty('--zona-h', `${z.h}px`);
  };
  medir();
  ScrollTrigger.addEventListener('refreshInit', medir);
  // Meal thumbnail of the "Revisa y guarda" screen, in fractions of the screen.
  const hueco = () => {
    const p = pantalla.getBoundingClientRect();
    const m = marco.getBoundingClientRect();
    return { x: p.left - m.left + p.width * 0.0555, y: p.top - m.top + p.height * 0.1056, w: p.width * 0.178, h: p.width * 0.178 };
  };

  gsap.set(pasos.slice(1), { opacity: 0, y: 28 });
  gsap.set($$('.etiquetas li', sec), { opacity: 0, scale: 0.6 });
  gsap.set([$('.v-hoy', sec), $('.telefono', sec)], { autoAlpha: 0 });

  const tl = gsap.timeline({
    defaults: { ease: 'none' },
    scrollTrigger: { trigger: sec, start: 'top top', end: 'bottom bottom', scrub: 0.6, invalidateOnRefresh: true },
  });
  const paso = (i: number, t: number) => {
    tl.to(pasos[i - 1], { opacity: 0, y: -28, duration: 0.25 }, t).to(pasos[i], { opacity: 1, y: 0, duration: 0.35 }, t + 0.2);
  };

  // 1. The full-bleed photo settles into the frame.
  tl.to(plato, {
    width: lado, height: lado,
    x: () => (ancho ? W() - lado() - $('.relato', sec)!.offsetLeft : (W() - lado()) / 2),
    y: () => (ancho ? (H() - lado()) / 2 : zona().y + (zona().h - lado()) / 2),
    borderRadius: 14,
    ease: 'power2.inOut', duration: 0.9,
  }, 0.1);
  // 2. Every food gets its name and calories.
  paso(1, 1.6);
  tl.to($$('.etiquetas li', sec), { opacity: 1, scale: 1, duration: 0.22, stagger: 0.12, ease: 'back.out(2)' }, 1.75)
    .to(cuenta, { v: total, duration: 1.05, onUpdate: () => { suma.textContent = n(cuenta.v); } }, 1.75);
  // 3. The photo becomes the one in the app, and one amount is corrected.
  tl.to($$('.etiquetas li', sec), { opacity: 0, duration: 0.2 }, 3.3)
    .to($('.telefono', sec), { autoAlpha: 1, duration: 0.4 }, 3.35)
    .set(revisa, { autoAlpha: 1 }, 3.35)
    .to(plato, {
      width: () => hueco().w, height: () => hueco().h, x: () => hueco().x, y: () => hueco().y,
      borderRadius: 5, ease: 'power2.inOut', duration: 1,
    }, 3.4)
    .to(plato, { autoAlpha: 0, duration: 0.15 }, 4.4);
  paso(2, 4.7);
  tl.to(editado, { autoAlpha: 1, duration: 0.15 }, 5.1)
    .to(editado, { y: () => pantalla.clientHeight - editado.offsetHeight, duration: 1.3, ease: 'power1.inOut' }, 5.6);
  // 4. Saving lowers the balance.
  paso(3, 7);
  tl.to($('.v-hoy', sec), { autoAlpha: 1, duration: 0.25 }, 7.15)
    .to(saldo, { v: antes - Number(sec.dataset.resta), duration: 0.8, onUpdate: pintar }, 7.15)
    .set([revisa, editado], { autoAlpha: 0 }, 7.45)
    .to({}, { duration: 0.6 });

  return () => {
    ScrollTrigger.removeEventListener('refreshInit', medir);
    sec.classList.remove('viva');
    cifra.textContent = n(antes - Number(sec.dataset.resta));
    unidad.textContent = 'kcal te quedan';
    suma.textContent = n(total);
  };
}

function alBajar(ancho: boolean) {
  const frase = $('.frase');
  if (frase) {
    // Words arrive one by one, as when dictating.
    gsap.from($$('span', frase), {
      opacity: 0.14, y: 26, duration: 1, stagger: 0.6, ease: 'power2.out',
      scrollTrigger: { trigger: frase, start: 'top 82%', end: 'bottom 55%', scrub: 0.4 },
    });
  }
  const barras = $('.codigo-barras');
  if (barras) {
    gsap.from($$('.barras rect', barras), {
      scaleY: 0, transformOrigin: '50% 100%', ease: 'power3.out', duration: 1, stagger: { amount: 1.4, from: 'start' },
      scrollTrigger: { trigger: barras, start: 'top 85%', end: 'top 30%', scrub: 0.4 },
    });
    const alto = () => $('.barras', barras)!.getBoundingClientRect().height;
    gsap.fromTo($('.lector', barras), { y: () => -alto() * 0.46 }, {
      y: () => alto() * 0.42, ease: 'none',
      scrollTrigger: { trigger: barras, start: 'top 60%', end: 'top -10%', scrub: 0.3, invalidateOnRefresh: true },
    });
  }
  if (ancho) {
    $$('.tira li').forEach((li, i) => {
      gsap.fromTo(li, { y: [60, 170, 100][i] }, { y: 0, ease: 'none', scrollTrigger: { trigger: '.tira', start: 'top bottom', end: 'top 15%', scrub: 0.4 } });
    });
  }
  const cierre = $('.cierre');
  if (cierre) {
    const v = ancho ? [340, 520, 220, 420, 260, 600] : [160, 240, 120, 200, 140, 0];
    $$('.lluvia img', cierre).forEach((img, i) => {
      gsap.fromTo(img, { y: v[i], rotation: i % 2 ? 40 : -40 }, {
        y: -v[i] * 0.12, rotation: 0, ease: 'none',
        scrollTrigger: { trigger: cierre, start: 'top bottom', end: 'bottom bottom', scrub: 0.5 },
      });
    });
  }
}

document.addEventListener('astro:page-load', () => {
  mm?.revert();
  const hero = $('.hero');
  if (hero) restar(hero);
  mm = gsap.matchMedia();
  mm.add({ ancho: '(min-width: 761px)', estrecho: '(max-width: 760px)', suelto: '(min-width: 1101px)', quieto: QUIETO }, (ctx) => {
    const { ancho, suelto, quieto } = ctx.conditions as Record<string, boolean>;
    if (quieto) return;
    const sec = $('.escena');
    const soltarEscena = sec ? escena(sec, ancho) : undefined;
    const soltarHero = hero ? desarmar(hero, suelto) : undefined;
    alBajar(ancho);
    return () => { soltarEscena?.(); soltarHero?.(); };
  });
});
document.addEventListener('astro:before-swap', () => { mm?.revert(); mm = undefined; });
