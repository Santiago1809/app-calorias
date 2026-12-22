import arroz from './assets/comida/arroz.webp';
import asada from './assets/comida/asada.webp';
import chicharron from './assets/comida/chicharron.webp';
import chorizo from './assets/comida/chorizo.webp';
import desmechada from './assets/comida/desmechada.webp';
import frijoles from './assets/comida/frijoles.webp';
import huevo from './assets/comida/huevo.webp';
import platano from './assets/comida/platano.webp';

/** Example meal. The figures match the ones shown in the app screens. */
export const META = 2400;
export const piezas = [
  { id: 'chicharron', nombre: 'Chicharrón', kcal: 330, img: chicharron },
  { id: 'platano', nombre: 'Plátano maduro', kcal: 175, img: platano },
  { id: 'chorizo', nombre: 'Chorizo', kcal: 215, img: chorizo },
  { id: 'frijoles', nombre: 'Frijoles', kcal: 190, img: frijoles },
  { id: 'huevo', nombre: 'Huevo frito', kcal: 95, img: huevo },
  { id: 'asada', nombre: 'Carne asada', kcal: 190, img: asada },
];
export const otras = { arroz, desmechada };

/** Position of each food on the square plate photo, in percent. */
export const etiquetas = [
  { nombre: 'Chicharrón', kcal: 330, x: 66, y: 22 },
  { nombre: 'Chorizo', kcal: 215, x: 29, y: 29 },
  { nombre: 'Plátano maduro', kcal: 175, x: 58, y: 36 },
  { nombre: 'Carne asada', kcal: 190, x: 29, y: 46 },
  { nombre: 'Arroz blanco', kcal: 195, x: 78, y: 45 },
  { nombre: 'Huevo frito', kcal: 95, x: 62, y: 55 },
  { nombre: 'Frijoles', kcal: 190, x: 31, y: 64 },
  { nombre: 'Carne desmechada', kcal: 120, x: 55, y: 77 },
];
export const SUMA_FOTO = etiquetas.reduce((t, e) => t + e.kcal, 0);
/** The rice is corrected from 150 g to 100 g in the review screen, so it drops from 195 to 130 kcal. */
export const TOTAL_PLATO = SUMA_FOTO - 65;
export const ANTES = 1990;

export const n = (v: number) => (v < 1000 ? `${v}` : `${Math.floor(v / 1000)}.${String(v % 1000).padStart(3, '0')}`);
