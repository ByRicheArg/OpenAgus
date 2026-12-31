# Tutorial de Open Agus

Es el mismo que se abre en Ayuda > Tutorial, donde cada paso se tilda solo cuando lo haces.

## 1. Calles y cruces

### El mapa y su lugar real

Un mapa está hecho de cuadrados de 300 metros, los tiles. Los agregas donde hacen falta: una línea de 10 km no necesita todo el partido, solo lo que se ve desde el colectivo.

Si le dices en qué lugar de la Tierra está tu mapa, todo lo demás se puede apoyar en lo real: la foto satelital, los nombres de las calles, las líneas, las paradas y los edificios. Hazlo primero: mover un mapa después es mucho trabajo.

Guarda seguido. Ctrl+Z deshace cualquier paso, también los grandes que arman una zona entera.

**Ahora tú**

- [ ] Abre Mapa > Lugar real, busca tu localidad y fija el lugar del mapa.
- [ ] Ahí mismo, carga la foto satelital: es lo que vas a calcar.
- [ ] Guarda el mapa con Ctrl+S.

### La calle y sus partes

Una calle tiene la calzada con los carriles, el cordón y la vereda de cada lado. Por los carriles anda la IA: cuántos son y para qué lado van importa más que la pintura.

Elige el tipo antes de dibujar: una calle de barrio de 7 a 9 metros, una avenida, una de tierra. Después lo puedes cambiar con clic derecho en la calle.

Dibuja de una punta a la otra con pocos clics. Un colectivo de 12 metros no entra en una curva de menos de unos 12 metros de radio. «Mover calles» marca en rojo la que está muy cerrada.

**Ahora tú**

- [ ] Con la herramienta Carreteras, elige un tipo a la izquierda, haz clic donde empieza la calle y después donde termina. Esc corta.
- [ ] Sigue desde un punto blanco, la punta de la calle, y haz una curva.

### Cruces

El cruce no se pone: se arma solo cuando una calle cruza a otra o termina en ella. Antes del clic lo ves en verde si sale bien y en rojo si no, con una marca donde falla.

Sale mal cuando el ángulo es muy cerrado o hay otro cruce demasiado cerca. Con dos muy juntos, te muestra las formas de hacerlos y eliges una.

Dentro del cruce hay carriles invisibles que unen una calle con la otra. Si falta uno, la IA nunca dobla ahí.

**Ahora tú**

- [ ] Dibuja una calle que cruce a otra y mira el color antes de hacer clic.
- [ ] Selecciona el cruce y ponle semáforos, o cámbiale las sendas peatonales, en las propiedades de la derecha.
- [ ] Abre Calles y edificios > Revisar cruces: te lista los que quedaron mal y los arregla.

### Mover y corregir

Con «Mover calles» mantienes una calle y tiras: se curva ahí. Si agarras un cruce, va entero con todas sus calles, y las casas del costado van con ellas.

El clic derecho en una calle tiene casi todo lo demás: enderezarla, cambiarle el tipo, poner un lomo de burro, cortarla o darla vuelta.

Corrige las calles antes de poner casas. Después también se puede, pero hay más para revisar.

**Ahora tú**

- [ ] Prende «Mover calles» y tira de una calle o de un cruce.
- [ ] Clic derecho en una calle > Forma > Enderezar toda la calle.

### Una zona entera, o a lo largo de una línea

«Calles de una zona» dibuja las calles reales de la parte que marques, con su ancho y su sentido, desde OpenStreetMap. Hace falta que el mapa tenga su lugar real, e Internet.

Para un mapa de colectivos conviene a lo largo de una línea: eliges la línea, qué tramo y hasta qué distancia de cada lado. Los tiles que faltan se agregan.

OpenStreetMap tiene errores. Después repasa la zona con la foto satelital: los sentidos, las avenidas con boulevard y las esquinas raras son lo que más falla.

**Ahora tú**

- [ ] Abre Calles y edificios > Calles de una zona, marca unas cuadras y ármalas.
- [ ] Revisa los cruces de esa zona.

## 2. Edificios

### Cómo se arma una cuadra

En nuestros barrios las casas van pegadas una a la otra, sobre la línea donde termina la vereda. Por eso lo que se ve desde el colectivo es una pared de frentes, no casas sueltas.

«Edificios de una zona» lo hace por ti: sigue la vereda, arma las esquinas con su ochava o en punta, y usa fotos de frentes reales de Argentina.

Hazlo cuando las calles estén listas. Si vuelves a armar la zona, lo que cambiaste a mano se respeta.

**Ahora tú**

- [ ] Abre Calles y edificios > Edificios de una zona, marca una o dos manzanas y ármalas.

### Tú eliges qué va en cada lugar

En la misma ventana pintas el mapa con un pincel, o una cuadra entera de un clic: casas bajas, casas de dos plantas, comercios, fábricas, edificios, baldíos o nada.

Una regla que casi siempre sirve: comercios en las avenidas y cerca de la estación, casas bajas adentro, fábricas y depósitos junto a la vía y las rutas. Un baldío cada tanto lo hace real.

**Ahora tú**

- [ ] Pinta una avenida con comercios y el interior con casas, y vuelve a armar la zona.
- [ ] Clic derecho en un edificio > Cambiar el edificio por, y elige otro.

### Carteles, árboles y todo lo demás

La herramienta Objetos tiene todo lo que tienes instalado. Un clic lo pone, R lo gira.

Lo que hace que se reconozca una esquina no es tanto: el cartel con los nombres, el poste, un árbol, el kiosco. Dedícale tiempo a las paradas y a las esquinas donde el colectivo espera.

«Carteles con tu texto» arma los carteles viales argentinos, y los de todas las esquinas de una zona con sus calles y alturas reales.

**Ahora tú**

- [ ] Pon un objeto: un árbol, un banco, lo que quieras.
- [ ] Abre Calles y edificios > Carteles con tu texto y pon un cartel.

## 3. Paradas, líneas y horarios

### Las paradas

La parada va junto al cordón, del lado de las puertas: aquí, el derecho. Una para cada sentido. El colectivo para si está a menos de 15 metros de su carril.

El nombre es el que usan el horario y las pantallas. Escríbelo como lo dice la gente: Rivadavia y Nazca, Estación Morón.

«Tracks GPS para calcar» tiene las líneas reales de Buenos Aires con sus paradas, y las pone todas al costado de la calle con un botón.

**Ahora tú**

- [ ] Con Lógica de juego > Paradas, pon dos paradas en la misma calle, a unas cuadras una de otra, y ponles nombre.
- [ ] Abre Calles y edificios > Tracks GPS para calcar y mira el recorrido de una línea que conozcas.

### De dónde se sale

El punto de inicio es donde aparece tu colectivo al entrar al mapa. Pon uno en cada cabecera y otro en la terminal, sobre el carril y mirando para donde se maneja.

**Ahora tú**

- [ ] Con Lógica de juego > Puntos de inicio, pon uno antes de la primera parada.

### La línea y sus viajes

Es una cadena. La línea es la 236. Un viaje es un sentido con sus paradas en orden: Morón a Laferrere. La vuelta es otro viaje.

Haces clic en las paradas en orden y el camino se busca solo por las calles. Si dice que no hay, alguna calle entre dos paradas no está unida o va para el otro lado.

El destino del cartel del colectivo sale del archivo de cochera (.hof). Se hace en Transporte público > Archivos de cochera, y va en la carpeta de cada colectivo.

**Ahora tú**

- [ ] En Transporte público > Líneas y horario crea una línea y un viaje, y haz clic en sus paradas.

### El horario

Un recorrido es el día de un coche: va, descansa, vuelve. Si la línea sale cada 10 minutos y la vuelta redonda dura una hora y media, hacen falta 9 o 10 coches, y esa cantidad de recorridos.

En «Recorridos y horas» puedes poner el horario real, de 377 líneas, o un coche cada tantos minutos. Calcula solo cuántos coches hacen falta.

Los recorridos que no manejas tú los hace la IA, con colectivos de la cochera. Sin cochera, la línea queda vacía.

**Ahora tú**

- [ ] En «Recorridos y horas» pon el horario real o el que se arma solo.
- [ ] Dales a los recorridos una cochera con colectivos.

### También pasan otras líneas

Por una avenida real pasan seis o siete líneas. «Colectivos de la IA» las pone por ti: las que pasan por tu mapa, con sus paradas y sus salidas reales.

Cada colectivo manejable le cuesta mucho a la computadora: el interior, los sonidos, los scripts. Por eso van en versión liviana: el mismo modelo por fuera, con vidrios negros y sin nada adentro. El tuyo, el que manejas, sigue completo.

**Ahora tú**

- [ ] Abre Transporte público > Colectivos de la IA, elige una línea y ponla en el mapa.

## 4. Revisar, probar y publicar

### Revisar el mapa

«Comprobar mapa» busca lo que va a fallar en el juego: archivos que faltan, paradas a las que nadie llega, viajes sin camino, cruces con un hueco. Casi todo se arregla con un clic.

Hazlo antes de cada prueba. Lo rojo rompe algo; lo amarillo conviene mirarlo.

**Ahora tú**

- [ ] Pasa Probar > Comprobar mapa y no dejes ningún error.

### Probar la IA sin salir

El botón que está al lado del que abre openOMSI hace andar autos, colectivos y gente aquí mismo, por tus calles. En un minuto ves lo que en el juego te llevaría media hora: un auto que frena por nada, un giro que nadie toma, un colectivo que se sale del carril.

Si alguno se queda quieto mucho tiempo, la ventana te dice dónde. Casi siempre es un cruce con un carril sin unir, o dos calles que se ceden el paso entre ellas.

**Ahora tú**

- [ ] Ve a un cruce y prueba la IA un minuto.

### Manejarlo

Maneja la línea entera, ida y vuelta, antes de publicar. Desde el colectivo ves lo que desde arriba no: un cordón que sobresale, un árbol en el carril, una parada a la que no se llega.

Si anda lento, mira qué pusiste en cantidad: lo que más pesa son los edificios con texturas grandes y los árboles. En Ver > Tiles cargados a la vez eliges cuánto mapa tiene abierto el editor.

**Ahora tú**

- [ ] Abre openOMSI con F5 y maneja tu línea.

### Publicarlo

Archivo > Exportar mapa para compartir arma un paquete con el mapa y lo que usa. Su archivo «readme» lista lo que viene de mods y lo que hace falta de OMSI 2.

Lo que hizo otra persona es suyo: pide permiso, o pon de dónde se baja en vez de incluirlo. Y escribe quién hizo cada cosa: a quien lo nombran, vuelve a ayudar.

Prueba el paquete en una instalación limpia, o pídeselo a un amigo, antes de dárselo a todos. En el texto pon la versión, qué necesita y qué falta terminar.

**Ahora tú**

- [ ] Exporta tu mapa.
- [ ] Prueba el paquete donde no estén tus archivos.
