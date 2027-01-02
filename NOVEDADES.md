# Novedades de OpenAgus

Cada versión lleva acá sus notas. Cuando `Cargo.toml` trae una versión nueva, GitHub arma el
programa y publica el release con el texto de su sección y las imágenes de
`docs/capturas/<versión>/`, en el orden y con los textos de su `pies.txt`.

## 0.9.32 - 2027-01-02

### Multijugador: los cruces y los archivos llegan
- **No se pierden más cruces.** Al guardar, el programa borraba los archivos de cruces que creía sin uso, y en un mapa compartido podían ser los que hizo el otro. Ya no borra nada de un mapa compartido.
- **Los que ya se perdieron se rehacen solos**, con las calles que tienen, y les llegan a todos.
- **Primero baja lo que estás mirando**, y cada cruce o casa aparece apenas está completo. Antes había que esperar a que llegaran cientos juntos.
- Botón **Volver a pedir lo que falta**, y el cartel de lo que falta dice por qué: un archivo que no tiene nadie, la opción de pasar mods apagada, o un mod que hay que instalar.

### La sincronización no se queda trabada
- Si el anfitrión **minimiza la ventana**, los demás pueden entrar y seguir trabajando igual.
- Si **se corta la conexión**, vuelve a entrar solo. Mientras tanto podés seguir, y lo que hizo cada uno se junta al volver.
- Mientras los mapas se están juntando no se puede tocar el mapa: lo que se hacía en ese momento se perdía.
- Si alguien espera para entrar mientras estás dibujando, te avisa.
- Al entrar a un mapa no se rehace nada por su cuenta: eso le llegaba al otro como cambios tuyos.

### Menos lag
- Por la conexión va **solo lo que cambió**, no todo el pedazo de mapa.
- Los archivos pesados van de a tramos, **sin frenar lo que hace el otro**.
- El guardado de cada tanto se hace de fondo, y cuando no estás tocando nada.
- De un pedazo de mapa donde cambió una casa ya no se vuelven a dibujar el terreno ni la pintura.

### Saber quién es quién
- Cada persona tiene **su color**, el mismo cuando vuelve a entrar, y un puntero grande con su nombre y lo que está haciendo. Lo que tiene seleccionado se ve con su color y su nombre.
- Si está en otra parte del mapa, **una flecha en el borde** dice para dónde y a cuánto. También aparece en el minimapa.
- Un clic en su nombre, arriba a la izquierda, te lleva con él. Doble clic **sigue su vista** hasta que muevas la tuya.
- Lo que escribe en el chat aparece al lado de su puntero.

### Track GPS para todos
- Cuando uno carga un **track GPS** o el recorrido de una línea, **lo ven todos**, también quien entra después. Cada uno lo muestra u oculta para sí; si uno lo quita, se quita para todos.

### Veredas
- **Solo cordón, sin vereda** y **Devolver la vereda** están ahora en **Sobre la calle**, junto a las entradas de garaje.

**Todos los que se conecten tienen que tener esta versión.** Las pruebas de dos personas se hicieron en una sola computadora, con una conexión lenta simulada; falta probarlo entre dos casas.

## 0.9.31 - 2027-01-01

### Dos personas, un mismo mapa, cada una por su cuenta
- En **Multijugador**, a cada uno le queda **una copia del mapa en su computadora**. Después cada uno puede seguir solo, a la hora que quiera.
- **Al volver a conectarse se junta lo que hizo cada uno** y queda guardado en las dos computadoras: calles, objetos, terreno, pintura, horarios y líneas, con los archivos que le falten al otro.
- Si los dos cambiaron lo mismo (el mismo objeto, la misma calle), al que se conecta le pregunta cuál queda. Todo lo demás se junta solo.
- Antes de juntar se guarda la versión de cada uno en el historial del mapa: siempre se puede volver atrás.
- Mientras están conectados se guarda solo cada tanto, y también al salir.
- **Sin conectarse**: «Mi mapa a un archivo…» hace un archivo para mandar por WhatsApp o mail, y «Juntar un archivo con el mío…» lo une con lo tuyo.
- Los dos tienen que tener esta versión. Los mapas que ya compartieron antes no tienen ese historial en común: conéctense una vez y a partir de ahí funciona.

### Bajar y subir calles con el teclado
- Seleccioná una calle y usá **Re Pág / Av Pág**: baja o sube de a 25 cm (con Shift, de a 5 cm), entera de cruce a cruce. Los cruces quedan a su altura, la calle se acomoda con pendientes suaves y el terreno la acompaña.
- Mientras dibujás, **Shift + Re Pág / Av Pág** cambia la altura de a 25 cm.

### Calles de tierra
- Botón **Calle de tierra** en Calles: una calle de tierra pisada, sin cordón, lista para dibujar, de 6 y de 8 metros.
- **Entradas de tierra** en Sobre la calle → Entrada de garaje → De tierra: con los bordes desparejos, en una calle de tierra o en una asfaltada.

## 0.9.30 - 2027-01-01

### Depósitos de colectivos
- **Arreglado: los depósitos no tenían piso** y las ruedas se hundían. Ahora el piso se pisa en los siete predios reales. Los que ya pusiste en tu mapa se arreglan al abrirlo: después guardalo y volvé a copiarlo a la carpeta de OMSI.

### Entradas a garajes y predios
- En **Sobre la calle → Entrada de garaje** elegís cómo es:
  - **Vereda bajada plana**: el cordón y toda la vereda bajan hasta la calle, con una pendiente a cada lado.
  - **Boca de asfalto, para colectivos**: el asfalto de la calle entra al terreno entre cordones redondeados, como en un cruce.
  - **Rampa sobre el cordón**: la que ya había, para portones muy juntos.
- Elegís el ancho (hasta 20 m) y cuánto sigue hacia adentro del terreno. Con Seleccionar la cambiás, la pasás al otro lado o la quitás.

### Rampas para discapacitados
- En **Cruces → Rampas en las esquinas**: un clic en la calle, junto a la esquina, baja los dos cordones en rampa, con la baldosa amarilla. Otro clic las quita.
- También todas las esquinas del mapa de una vez.

### Calles sin vereda
- En **Boulevares y carriles → Solo cordón, sin vereda**: un clic le saca la vereda a la calle y deja el cordón. De los dos lados o solo del que tocás, una cuadra o la calle entera.
- **Devolver la vereda** la pone de nuevo como estaba.

## 0.9.29 - 2027-01-01

### Probar el mapa en el juego
- Botón nuevo **Copiar el mapa a la carpeta de OMSI** (arriba, al lado de Guardar, y en el menú Archivo): guarda el mapa y lo copia con todo lo que usa a la carpeta de OMSI 2. Después abrís OMSI 2 u openOMSI por su cuenta y lo elegís. Solo copia lo que cambió.
- **Arreglado: los trenes de la IA no aparecían en el juego.** Al copiar o compartir el mapa iba la formación pero no sus vagones. Ahora van, también en «Exportar mapa para compartir».

### Colectivos de la IA
- **Más seguido que en la realidad**: una línea que pasa cada veinte minutos y tiene pocas cuadras en el mapa casi no se ve. Podés pedir que pase al menos uno cada tantos minutos, también en las líneas que ya pusiste.
- **Elegís qué parada se pone**: la invisible de OMSI, las del editor o cualquiera que tengas instalada.
- **Quitar una línea**, sola o con sus paradas.

### El 3D de Google dentro del mapa, en tiempo real
- Menú **Mapa → El lugar en 3D (Google)**: los edificios, los árboles y el suelo de Google Maps aparecen en la vista, en su lugar, como las imágenes satelitales. Se van cargando a medida que te movés y podés dibujar las calles encima.
- Es solo para mirar: no se guarda en la computadora ni entra en el mapa.
- Necesita una clave gratis de Cesium ion (uso personal). La primera vez se abre la ventana que explica cómo sacarla: cuenta gratis, «Access Tokens», copiar el «Default Token» y pegarlo ahí.
- El mapa tiene que estar ubicado en el lugar real, igual que para las imágenes satelitales.
- Elegís la opacidad, la altura, el detalle y si se esconde el suelo del mapa.
- El detalle depende de cada ciudad: donde Google no tiene edificios en 3D se ve el suelo con la foto.

### Multijugador
- Las **imágenes satelitales** les aparecen a los demás: al entrar se les cargan solas las de los mismos tiles, de la misma fuente. Cada uno tiene que tener esta versión.

### En la calle
- Las **entradas de garaje** ahora se pisan: el colectivo sube la rampa en vez de atravesarla. Las que ya pusiste se arreglan al abrir el mapa.

### Traducción
- 60 textos que seguían en inglés ya están en español, entre ellos todo el editor de cruces.

### Actualizaciones
- Si Windows no deja reemplazar el programa («Acceso denegado»), ahora insiste unos segundos y no se traba si quedó otra ventana del editor abierta.

## 0.9.28 - 2027-01-01

### Los colectivos de la IA desaparecen al terminar el recorrido
- Igual que los trenes: cuando paran en la última parada, se van. Antes se quedaban en la punta esperando la próxima salida.
- Vale para las líneas que ponés con «Colectivos de la IA». Las que ya tenías se arreglan al abrir el mapa; después guardalo.
- Las líneas que manejás vos siguen como estaban.

## 0.9.27 - 2027-01-01

### Nombre, descripción y foto del mapa, desde la pantalla de inicio
- Cada mapa tuyo tiene un lápiz en la lista. También está el botón «Nombre, descripción y foto…» debajo.
- Elegís cualquier foto y se recorta sola. Se guarda sin tener que abrir el mapa.
- Con el mapa abierto está en el menú Mapa.
- Los mapas del propio OMSI 2 no se tocan: primero hacés una copia con clic derecho.

### Un objeto al azar
- Con Mayús+N te queda en la mano un objeto al azar de la lista que estás viendo: la carpeta abierta, los favoritos o lo que buscaste. Apretás de nuevo y sale otro, sin repetir hasta que salieron todos.
- Con «Otro al azar después de cada clic» cambia solo cada vez que ponés uno.
- También hay un botón en la herramienta Objetos. La tecla se puede cambiar en los ajustes.

### Arreglado: avenidas de mano única
- En una avenida de mano única con varios carriles, el cruce conectaba uno solo y los demás quedaban cortados. Ahora siguen todos, con boulevard o sin él, y donde empieza la avenida se entra a todos.
- Los cruces con boulevard que ya tenías se rehacen solos al abrir el mapa.

### Arreglado: trenes y colectivos
- Los trenes desaparecen cuando paran en la última estación. Antes se quedaban esperando hasta la vuelta. Los que ya tenías puestos se arreglan al abrir el mapa; después guardalo.
- Los colectivos articulados salen enteros, estacionados y en la IA. Los que ya pusiste, borralos y ponelos de nuevo.

### Abre más rápido
- El programa leía todos los objetos de OMSI cada vez que lo abrías, y con muchos instalados tardaba minutos. Ahora los recuerda: la primera vez tarda como siempre y después lee solo lo que cambió.

## 0.9.26 - 2027-01-01

### Trenes nuevos: San Martín, Belgrano Norte, Mitre y Roca
- **San Martín**: locomotora SDD7 o la GT22 A924, con coches Puzhen.
- **Belgrano Norte**: locomotora G22 de Ferrovías con sus coches rojos, y vía métrica.
- **Mitre, Roca y Sarmiento**: trenes eléctricos CSR. El del Roca lleva pantógrafo.
- Están en la misma ventana de trenes que los Toshiba, con vías nuevas sin tercer riel. Elegís cuántos coches llevan.
- Los eléctricos usan los sonidos del Toshiba. Los diésel llevan un motor de locomotora que acelera con el tren, grabado por Ron Furto (de libre distribución).
- Son modelos propios, dibujados mirando fotos: las medidas son aproximadas. Si ves algo que no es como en la realidad, avisá.

### Pozos y parches en la calle
- En la pestaña «Lomos y garajes», junto a los lomos de burro, están «Pozos» y «Parches de asfalto». Hacés clic en la calle y aparecen.
- Cada clic hace otros distintos. Con clic encima cambiás la profundidad, o tocás «Otros» para que salgan en otros lugares.
- No son solo un dibujo: la calle baja de verdad y las ruedas lo sienten.

### Arreglado: cruces con una diagonal corta en el medio
Cuando dos calles se unían por una diagonal corta, como al costado de una plaza, había giros que quedaban sin carril o daban toda la vuelta. Ahora van por la diagonal. En un mapa que ya tenés, hay que borrar ese cruce y volver a hacerlo.

## 0.9.25 - 2027-01-01

### Arreglado: los trenes y los colectivos de línea salen en la prueba de conducción
«Prueba de conducción» abría el juego sin hacer correr los horarios, así que no aparecían ni los trenes ni los colectivos de línea. Ahora sí, si el mapa los tiene puestos.

### Trenes: ida y vuelta en dos vías
- Con dos vías paralelas, tocás «Elegir la vía de vuelta» y hacés clic en la de al lado. Sirve aunque una sea más larga que la otra.
- Si en las dos los trenes van para el mismo lado, te lo dice y te explica cómo darla vuelta.
- Los trenes que ponés con «Probar la IA» ya abierta aparecen sin tener que cerrarla.

### Arreglado: el vagón se hundía en los pasos a nivel
Ya no baja al cruzar la calle. Los pasos a nivel que ya tenías puestos se arreglan solos al abrir el mapa. Además, la pestaña «Barreras» ahora se llama «Pasos a nivel».

### Colectivos instalados
- Aparecen enseguida. Con muchos instalados podían tardar más de un minuto, y mientras tanto solo se veía el que trae el programa.
- Salen todos: antes la lista se cortaba en 200. Los packs con muchas variantes van en un solo renglón, que se abre.
- Al hacer clic en «Buscar» ya no se cierra la lista. Lo mismo en las paradas, los vehículos y los cruces.
- «Buscar de nuevo», por si instalás uno con el programa abierto.

### Autos de la IA
- Algunos se veían solo con las ruedas. Ahora se muestra la carrocería que muestra el juego. Si te sigue pasando con alguno, avisá cuál es.

## 0.9.24 - 2027-01-01

### Nuevo: puentes argentinos
Cuatro modelos nuevos, hechos mirando fotos de puentes de acá. Los elegís donde siempre, al dibujar una calle elevada o con «Puentes» en la vista de juego, y también se pueden poner en un puente que ya tenías.
- **Baranda amarilla:** muro bajo de hormigón con caño amarillo arriba.
- **Muro amarillo:** el muro pintado y gastado, con caño galvanizado.
- **Autopista:** muros New Jersey, como los de la General Paz.
- **Autopista con cerco:** lo mismo, con el cerco blanco curvo para pasar sobre vías.

Todos llevan vigas de hormigón por abajo, columnas redondas con su travesaño y, en las puntas, muros de placas.

### Nuevo: guardarraíles y muros al costado
- Seleccionás una calle y, en «Guardarraíles y muros», elegís qué poner y de qué lado: izquierda, derecha o los dos. Sigue las curvas y las subidas.
- Hay **guardarraíl** galvanizado, **muro New Jersey**, **muro de placas** para las rampas y **cerco curvo**.
- Lo podés acercar o alejar del borde de la calle.

## 0.9.23 - 2027-01-01

### Nuevo: los Toshiba ya vienen con sonido
- Traen **bocina, puertas y freno**, de Riche: tocan bocina al salir, abren y cierran las puertas en cada estación y sueltan el aire al frenar. Se oyen en el juego.
- El motor y la rodadura no vienen todavía. Si tenés un tren de Open Rails o MSTS, los sacás de ahí con «Otros sonidos…», en «Trenes de la IA».
- Si ya habías puesto trenes, tocá otra vez «Poner los trenes» para que suenen.
- **Barreras:** en la 0.9.22 puse que no había, y sí hay. La herramienta «Barreras» de las carreteras arma el paso a nivel donde se cruzan una calle y una vía.

## 0.9.22 - 2027-01-01

### Nuevo: trenes de la IA
Los **Toshiba del Sarmiento y del Urquiza** andan solos por las vías de tu mapa, cada uno a su hora, como los colectivos de la IA. Está en «Transporte público > Trenes de la IA».
- **Cuatro pinturas:** Sarmiento en TBA y en Ferrocarriles Argentinos, Urquiza en Ferrocarriles Argentinos y en amarillo. Elegís cuántos coches lleva.
- **Por qué vía:** el editor busca las vías del mapa y te las marca. En una vía doble van por la izquierda y vuelven por la de al lado; en una simple, el mismo tren va y vuelve.
- **Estaciones:** las marcás con un clic sobre la vía y el tren para ahí.
- **Cada cuánto:** la frecuencia, el primero, el último y la velocidad.
- **Vías nuevas** para dibujar como una calle, con durmientes, piedra y tercer riel: trocha ancha para el Sarmiento y media para el Urquiza, simple o doble.
- Se los ve andar en «Probar la IA».
- **Ponerles sonidos:** si tenés un tren de Open Rails o MSTS, elegís su carpeta Sound y los Toshiba suenan en el juego con eso: motor, rodadura, puertas y bocina. Los audios quedan solo en tu computadora; el programa no trae ninguno.

El modelo es liviano, para verlo pasar: no se maneja. En los pasos a nivel no hay barreras, así que los autos no lo esperan.

### Nuevo: las terminales de la línea 1 y de EDO en Morón
- Hechas mirando las vistas 3D de Google Earth, con sus galpones, oficinas, portones y playones.
- Van vacías: los colectivos los ponés vos con «Colectivos estacionados».
- Están en la pestaña «Argentina» de los objetos.

## 0.9.21 - 2027-01-01

### Arreglado: el editor se tildaba
Estas herramientas trabajaban con la ventana parada, y en un mapa grande parecía colgado. Ahora lo hacen aparte: ves el avance y podés seguir trabajando. Los tiempos son en un mapa de prueba de 282 tiles, del tamaño de un recorrido entero.
- **«Probar la IA»** tardaba unos 16 segundos en arrancar, y volvía a frenar cada vez que te movías lejos o cambiabas una calle. Ahora tarda poco más de 1 segundo y el tránsito sigue andando mientras se actualiza.
- **«Ver si las líneas circulan en el juego»** tardaba más de un minuto y medio. Ahora, poco más de 1 segundo.
- **«Colectivos de la IA»:** poner las líneas es casi 3 veces más rápido y dice por cuál va. La lista de colectivos instalados y sus skins también se leen aparte.
- **«Flechas del recorrido»** busca los giros 3 veces más rápido.
- **Recuperar un autoguardado, abrir un mapa y volver a una copia anterior** muestran un cartel mientras cargan, en vez de dejar la ventana congelada.
- **Los edificios reales de Argentina** se leen aparte antes de ponerse.

Si igual se te tilda algo, mandame el archivo `openagus.log`, que está en la carpeta `.openomsi/logs` de tu usuario de Windows: dice qué estaba haciendo el editor en ese momento.

### Nuevo: los predios de la línea 216, hechos de nuevo
- **Morón y Libertad,** modelados de cero mirando las vistas 3D de Google Earth: galpones de techo curvo, oficinas, portones, playones, canteros y árboles en su lugar.
- **El galpón de enfrente,** cruzando Rawson, es nuevo.
- Van vacíos: los colectivos los ponés vos con «Colectivos estacionados».
- Están en la pestaña «Argentina» de los objetos.

## 0.9.20 - 2026-12-31

### Arreglado: autos que andaban en «Probar la IA» y no en el juego
- **Los autos vuelven a salir en openOMSI.** Al marcar en «Tráfico e IA» qué grupos circulan, el editor guardaba el grupo sin su curva de horarios, y openOMSI lo tomaba como «ninguno».
- **Los mapas que ya quedaron así se arreglan con un botón:** abrí **Probar → «Probar la IA»**. La ventana dice qué va a pasar en el juego y qué falta: cambios sin guardar, un mapa sin autos propios o autos sin horario.
- **También revisa las líneas,** con los horarios del propio openOMSI: cuántas salidas tiene cada una por día y por qué no saldría alguna.
- Acordate de que los colectivos salen en el horario de su línea: en el juego elegí una hora en la que circulen.

### Nuevo: flechas del recorrido
- **Transporte público → «Flechas del recorrido…»:** pone solo una flecha amarilla con el número de la línea en cada giro. En openOMSI se ven con la opción «Flechas de ruta colocadas en el mapa».
- **Si querés, también carteles verdes** en la vereda antes de cada giro. Vienen apagados.

### Nuevo: estaciones y edificios de gobierno
- **Estación Once, Estación Constitución, Casa Rosada, Congreso y Cabildo,** en la pestaña «Argentina» de los objetos. Tienen la planta real y las fachadas hechas mirando fotos.
- Se ponen con un clic o, si tu mapa está ubicado en la Tierra, todos en su lugar real.
- Las estaciones traen el edificio y el hall; los andenes y las vías van aparte.

### Mejoras en los colectivos de la IA
- **Varios colectivos por línea,** mezclados, cada uno con su skin.
- **Tu propio track:** un archivo GPS tuyo puede ser una línea más.

### Los menús, ordenados por tema
- **Abajo, en las calles:** carriles junto a los bulevares, y lomas de burro, entradas de garaje y finales de calle todos juntos.
- **Arriba:** «Calles y edificios», «Transporte público» y «Probar» reúnen lo que estaba repartido en el menú Mapa.
- **Los carriles se unen dibujándolos** sobre el cruce.

## 0.9.19 - 2026-12-31

### Nuevo: colectivos estacionados para garajes y terminales
- **Mapa → «Colectivos estacionados…»:** marcás un rectángulo en el mapa y lo llena de colectivos. Los ves dibujados, y cuántos entran, antes de ponerlos.
- **Elegís qué colectivos y con qué skin.** Podés mezclar varios: el Ugarte que viene con el programa o cualquiera que tengas instalado.
- **Elegís cómo se acomodan:** uno al lado del otro, a 60°, a 45° o en fila, para qué lado miran, cuánto espacio dejan y qué tan lleno está el lugar.
- **Se apoyan en el piso** que haya abajo, sea la tierra o un playón.
- **También de a uno,** con un clic, como cualquier otro objeto.
- **Son livianos:** el mismo modelo por fuera, con vidrios negros y sin interior. De lejos usan uno más simple.
- Todo se deshace de una vez.

## 0.9.18 - 2026-12-31

### Nuevo: colectivos de la IA con líneas reales
- **Mapa → «Colectivos de la IA…»:** te lista las líneas reales que pasan por tu mapa. Elegís cuáles y las pone con su recorrido, sus paradas y sus horarios. Se deshace de una vez.
- **Viene con un colectivo adentro: el Ugarte Europeo IV OH1618.** Trae las skins de la 105, 110, 124, 126, 166, 236, 504 y 582, y el blanco. Cada línea agarra sola la que tiene su número.
- **También sirve cualquier colectivo que tengas instalado.** Hace una copia liviana: el modelo de afuera queda como está, con los vidrios negros y sin el interior, los scripts ni los sonidos. El tuyo no se toca.
- **Si preferís, van completos,** tal como están instalados.

### Nuevo: probar la IA sin salir del editor
- **Un botón al lado del de openOMSI:** andan autos, colectivos y gente por tus calles, ahí mismo.
- **Si algo se traba, te dice dónde** y te lleva. También podés seguir a un vehículo.
- Nada de eso se guarda en el mapa.

### Nuevo: tutorial completo
- **Ayuda → «Tutorial»:** 17 lecciones en cuatro partes: calles y cruces, edificios, paradas con líneas y horarios, y revisar, probar y publicar.
- **Cada una tiene una explicación corta y algo para hacer en tu mapa.** Los pasos se tildan solos cuando los hacés, y queda guardado por dónde ibas.
- También se puede leer [en la web](https://github.com/ByRicheArg/OpenAgus/blob/main/docs/TUTORIAL_ES.md).

### Arreglado
- **Dos calles paralelas muy pegadas ya no se borran en el cruce,** por [augustt0](https://github.com/augustt0). Antes el cruce se estiraba y se comía un pedazo de una.

### Créditos del colectivo
- **Modelo 3D:** El Rishe (Riche). **Exportado a OMSI, algunas texturas y sistemas:** Lucas Aranda.
- **Skins:** Lucas Aranda (110 y 582), Santino Giupponi (126 y Empresa Línea 216), Juan Abramowitz (105).
- Está prohibido convertirlo a otros simuladores (PBSU).

## 0.9.17 - 2026-12-31

### Nuevo: mover calles
- **«Mover calles» (barra de abajo, menú Mapa o clic derecho):** mantenés el botón sobre una calle, tirás y se curva ahí. Si agarrás un cruce, se mueve entero con todas sus calles.
- **Las casas y lo que está al costado van con la calle.** Se puede apagar.
- **Te avisa en rojo si la curva queda muy cerrada** para un colectivo.
- **La punta de una calle se engancha sola** a la calle donde la soltás.
- **Clic derecho → Forma → «Enderezar toda la calle»:** la deja recta de un cruce al siguiente.

### Nuevo: los cruces
- **Ves el cruce antes de hacer clic:** en verde si sale bien, en rojo si no, con una marca donde falla.
- **«Revisar cruces» (menú Mapa):** recorre el mapa, lista los que quedaron mal y los arregla de a uno o todos juntos.
- **Dos cruces muy juntos:** te muestra las formas de hacerlos (uno grande, dos separados o uno corrido un poco), las ves en el mapa y elegís.
- **Una calle que se divide en dos justo donde la cruza otra,** como Eva Perón llegando al centro, ahora sale bien.

### Nuevo: manzanas de edificios, por augustt0
- **«Edificios de una zona» → «Manzanas de edificios»:** un clic en una manzana y la llena de edificios de departamentos pegados, con sus patios, balcones y tanques. Gracias a [augustt0](https://github.com/augustt0) por hacerlo.

### Nuevo: borrar por tipo
- **Editar → «Borrar por tipo…»:** elegís casas, calles, árboles, carteles o todo, y si es en una zona que marcás o en lo que tenés seleccionado. Se deshace de una vez.

### Arreglado
- **La prueba de manejo arranca donde corresponde** (también de augustt0).

### Cambió
- **La dirección en GitHub ahora es [ByRicheArg/OpenAgus](https://github.com/ByRicheArg/OpenAgus)** y la página es [byrichearg.github.io/OpenAgus](https://byrichearg.github.io/OpenAgus/).
- **Ya no sale el paquete con el nombre viejo, openMapper.** Si tu versión es anterior a la 0.8.2, bajá esta a mano.

## 0.9.16 - 2026-12-31

### Nuevo: cuadras enteras con frentes reales
- **«Edificios de una zona» arma las casas pegadas, siguiendo la vereda:** esquinas con ochava o en punta, techos de teja, chapa o losa, tanques, medianeras y patios.
- **Los frentes son 387 fotos reales** de casas, edificios, comercios, talleres, fábricas y depósitos de Argentina. Son de Wikimedia Commons, cada una con su autor en `AUTORES.txt`.
- **Terrenos baldíos y edificios en obra:** con paredón, chapas o alambrado, portón y pasto alto. Vos elegís cuántos.
- **Estaciones de servicio:** donde el mapa real tiene una, pone un modelo que ya tengas instalado, si es posible de la misma marca. Si no tenés ninguno, te avisa y deja el lugar libre.

### Nuevo: vos elegís qué va en cada lugar
- **Pintás el mapa con un pincel, o una cuadra de un clic:** casas bajas, casas de dos plantas, comercios, fábricas y depósitos, edificios, baldíos o nada. Queda guardado con el mapa.
- **Clic derecho en un edificio → «Cambiar el edificio por».** Lo que cambiás a mano se respeta si volvés a armar la zona.

### Nuevo: a lo largo de una línea de colectivo
- **Las calles y los edificios de una zona se pueden armar siguiendo el track GPS de una línea:** elegís la línea, qué tramo y hasta qué distancia a cada lado. Si faltan cuadros del mapa, los suma.

### Arreglado
- **El Metrobus ya no queda más alto que el cruce.** Los que ya están puestos se arreglan solos al abrir el mapa.

## 0.9.15 - 2026-12-29

### Nuevo: carteles argentinos con tu texto
- **Mapa → «Carteles con tu texto…»** (o el botón en Objetos → Carteles y calle). Elegís el modelo, escribís y lo ves antes de ponerlo.
- **11 modelos:** columna con brazo sobre la calle, pórtico de autopista, destinos con distancias, límite de localidad, escudo de ruta nacional o provincial, servicios, obras, poste kilométrico, esquina de Morón, esquina de Buenos Aires y chapa en la pared.
- **Se cambia todo:** el texto, la franja de arriba, el color, la flecha, el tamaño de las letras y la altura.
- **Va solo al cordón y mira al tránsito** del lado donde hacés clic. Con Shift lo ponés donde quieras.
- **Un cartel ya puesto se puede volver a editar:** elegilo y tocá «Cambiar el texto del cartel».

### Nuevo: los carteles de las esquinas, con la calle y la altura reales
- **Con un botón, todas las esquinas de la zona:** cada una con el nombre de sus calles, la altura de la cuadra y la flecha del sentido.
- **De dónde salen los datos:** los nombres, de OpenStreetMap; la altura, de Georef, el servicio oficial de Argentina; y la flecha, de cómo van los autos en tu mapa. Hace falta Internet y que el mapa tenga su lugar real.
- **Donde no se conoce la altura,** el cartel sale sin ella y te avisa cuántos son.

### Arreglado
- **«Conectar con Claude» ahora sí se abre.** En la 0.9.13 y la 0.9.14 el menú estaba, pero la ventana no aparecía.

## 0.9.14 - 2026-12-29

### Nuevo: el Obelisco de Buenos Aires
- **Con sus medidas reales:** 67,5 metros de alto y 6,8 de lado, con la punta, las cuatro ventanitas y la puerta del lado oeste.
- **Las cuatro leyendas de las paredes,** una por cara, a la altura y con el ancho que tienen de verdad.
- **De noche se ve iluminado.**
- **La isla donde está parado** es un objeto aparte: adoquines, cordón amarillo, el cantero con plantas y la torre de reflectores. Podés poner el Obelisco solo o con su isla.
- **En su lugar real:** si tu mapa llega a Corrientes y 9 de Julio, «Poner todo en su lugar real» lo pone donde va, girado como está. Las calles de alrededor las hacés vos.

### Cambió: «Edificios de Argentina» en vez de «Morón»
- **El grupo de objetos «Morón» ahora se llama «Edificios de Argentina».** Están los de Morón y el Obelisco, todos juntos, y ahí se van a ir sumando los próximos.
- **Los mapas que ya tenías no cambian:** los edificios de Morón que pusiste siguen en su lugar.

## 0.9.13 - 2026-12-29

### Nuevo: conectar OpenAgus con tu propio Claude
**Archivo > Conectar con Claude.** Es opcional y viene apagado: el que no lo quiere no tiene que hacer nada.

- **Claude ve lo mismo que vos:** el mapa que tenés abierto, la ventana del editor, tus últimos pasos y los errores que salieron. Si algo falla, le decís «mirá» y no hace falta mandarle capturas.
- **Solo mira cuando le pedís algo.** No te está mirando todo el tiempo.
- **¿Que también haga cambios?** Es un permiso aparte. Cada cambio aparece avisado y se deshace con Ctrl+Z. No puede guardar, ni abrir otros mapas, ni escribir los scripts del mapa.
- **Cada uno usa su cuenta.** Hace falta la app de Claude en la computadora. Lo que mira cuenta en el límite de tu plan.
- **Solo dentro de tu computadora:** no se puede conectar nadie de afuera. Lo que Claude mira sí va a Claude, junto con tu mensaje.

**Cómo se conecta (una sola vez)**
1. Cerrá la app de Claude por completo.
2. En OpenAgus, abrí Archivo > Conectar con Claude y tocá «Agregar OpenAgus a Claude».
3. Tildá «Dejar que Claude vea este mapa mientras OpenAgus está abierto».
4. Abrí Claude y pedile: «mirá mi mapa de OpenAgus».

Si usás Claude Code, en la misma ventana está el comando para copiar.

Si cambiás OpenAgus de carpeta, volvé a tocar «Agregar OpenAgus a Claude».

### También
- Los errores que muestra el editor ahora quedan anotados en el registro (`openagus.log`), así es más fácil saber qué pasó.

## 0.9.12 - 2026-12-28

### Arreglado: «Poner estas paradas en el mapa»
- **Ahora las pone aunque todavía no hayas hecho la calle:** deja un poste en el suelo, al costado del recorrido. Antes no ponía nada.
- **También funciona con las calles que están lejos de la vista.** Antes algunas no se tenían en cuenta y esas paradas faltaban.
- **Del lado correcto:** cada parada va del lado por donde circula el colectivo, tanto a la ida como a la vuelta.
- **Elegís el modelo ahí mismo:** poste, refugio, Parada segura, techo de chapa o cemento. Donde el modelo no entra, pone un poste.
- **Te dice qué pasó:** cuántas puso, cuántas quedaron sin calle y cuántas ya estaban.

## 0.9.11 - 2026-12-28

### Líneas que faltaban y paradas en los tracks de GPS
- **La 257, la 354, la 580 y otras más:** «Tracks GPS para calcar» y su lista «Todas las líneas de Buenos Aires» solo tenían las líneas de OpenStreetMap. Ahora suman las que ahí faltan, con el recorrido de los datos abiertos oficiales. Dicen «oficial» al lado del número. También hay de La Plata, Junín, Paraná y Bariloche.
- **La lista abre al toque,** aunque OpenStreetMap esté lento o no conteste: las oficiales vienen con el programa.
- **Las paradas de cada recorrido:** tildá «Mostrar las paradas de colectivo del recorrido» y las ves sobre el mapa, con su nombre. Desde la lista podés ir a cada una.
- **«Poner estas paradas en el mapa»** las coloca todas juntas al costado de la calle, con su nombre y el modelo que tengas elegido en Paradas. Donde todavía no hiciste la calle no pone nada. Se deshace en un paso.
- **¿Un recorrido grabado con el celular, o de una línea que no está?** Muestra las paradas de los colectivos que pasan por esas mismas calles, del lado por donde va el tuyo.
- **De cuándo son:** los datos oficiales son de 2024. Una línea puede haber cambiado desde entonces, y algunos ramales tienen un solo sentido.

### Metrobus: el cantero con plantas
- **Donde el carril se corre para dejar lugar a la estación** ahora hay un cantero, como en Juan B. Justo al 8100: tierra con plantas, borde de hormigón y la defensa amarilla del lado de los autos.
- **Aparece solo** en las estaciones que pongas. Si no lo querés, destildalo en el aspecto del carril de Metrobus.

## 0.9.10 - 2026-12-28

### Horarios reales de los colectivos
- **377 líneas con su horario real,** ramal por ramal, ida y vuelta: días hábiles, sábados y domingos. Están las de Capital y el conurbano (nacionales, provinciales y municipales), La Plata, Junín, Paraná, Bariloche y Mar del Plata.
- **Vos elegís:** en «Líneas y horario», «Recorridos y horas», ahora podés poner **el real** o **el generado por OpenAgus**.
- **El real:** si tu línea se llama 236, ya te propone sus ramales y elige el que va entre las puntas de tu recorrido. «Armar el horario» reparte las salidas entre los coches que hacen falta, cada uno va y vuelve con su descanso.
- **El generado:** un coche cada tantos minutos, desde y hasta la hora que quieras. También podés seguir armando cada coche a mano, como antes.
- **Si tu mapa empieza a mitad de camino,** le decís cuántos minutos después de la cabecera pasa por la primera parada.
- **¿No está tu línea?** Copiá la tabla de horarios de una página o un PDF y pegala: OpenAgus la entiende.
- **De dónde salen:** de los datos abiertos oficiales de colectivos (verano y otoño de 2024), y más nuevos para la 1, 166, 174, 181 y 236. Cada ramal dice su fuente. Una línea puede haber cambiado desde entonces.

## 0.9.9 - 2026-12-28

### Metrobus: el carril con un clic, como en Juan B. Justo
- **Agregá el carril a cualquier avenida:** Carreteras, Paradas, «Carril de Metrobus por el medio». Un clic en la calle lo pone y otro lo quita. Puede ser una sola cuadra o toda la avenida. La calle tiene que tener carriles en los dos sentidos.
- **La estación lo pone sola:** si hacés clic para poner una estación en una calle sin carril, se agregan las dos cosas juntas. Deshacer las quita juntas.
- **Aspecto nuevo, sacado de fotos de Juan B. Justo:** hormigón gris claro, cordón amarillo redondeado por bloques y doble línea amarilla al medio.
- **Pintado en el carril:** BUS con el rombo, solo BUS, o SOLO BUS como antes.
- **La bocacalle:** el hormigón sigue de largo entre líneas amarillas cortadas, con la línea blanca donde frena el colectivo.
- **Postes amarillos** con franjas reflectivas en la punta de cada cordón, y en fila entre los dos carriles en las estaciones.
- **¿Ya tenías un corredor?** Seleccioná la calle y en sus propiedades usá «Aspecto del carril de Metrobus», «Ponerle este aspecto». Cambia todo, estaciones incluidas, sin moverlas. Los postes entre los carriles de una estación aparecen en las estaciones nuevas.

## 0.9.8 - 2026-12-28

### Badenes en las esquinas, por donde cruza el agua
- **Un badén de hormigón** sigue la línea del cordón de una esquina a la otra y cruza la boca de la calle que entra de costado, con tierra y un hilo de agua en el medio.
- **La calle baja de verdad ahí,** unos 4 centímetros: el colectivo lo siente al pasar.
- **Se pone con un clic:** Carreteras, Cruces, «Agua en las esquinas». Hacé clic en la calle que cruza el agua. Otro clic lo quita.
- **En todo el mapa de una vez:** «Todas las esquinas» los pone a lo largo de la calle principal de cada cruce. Las calles de tierra no llevan. Se deshace todo junto.
- Funciona en los cruces dibujados a mano, en los que están muy juntos y en los del generador de calles.

## 0.9.7 - 2026-12-28

### Lomos de burro nuevos
- **Lomo de burro:** franjas blancas gastadas a lo largo y línea de detención para cada mano. Baja antes del cordón para que corra el agua.
- **Lomo corto y redondo:** de asfalto nuevo, con franjas blancas.
- **Reductor de goma:** tramos amarillos y negros con un poste en cada punta.
- **Tachas amarillas (tortugas):** tres filas a lo ancho de la calle.
- **Senda peatonal elevada:** ahora tiene triángulos blancos en las rampas. El badén tiene mejor cemento.
- Se ponen como antes: clic derecho en la calle, «Lomo de burro o badén acá». Los que ya tenías se rehacen solos con el modelo nuevo al abrir el mapa.

### El boulevard ya no se corta
- **En un lomo de burro o un badén** el boulevard sigue entero.
- **En una senda peatonal** se abre solo el ancho de la senda, con las puntas redondeadas y un piso de baldosas para esperar en el medio.
- Los que ya tenías cortados se arreglan solos al abrir el mapa.

### Mapas grandes
- **Se cargan por partes sin tener que activarlo:** si el mapa tiene miles de calles y objetos, se carga lo que está cerca de la cámara y el resto a medida que te movés.
- **Si un mapa no terminó de cargar la última vez,** la próxima se abre con solo 9 tiles alrededor de la cámara.
- **Usa mucha menos memoria:** antes guardaba todas las texturas abiertas y no las soltaba nunca.
- Se cambia en Ver > Tiles cargados a la vez.

### El editor ya no se traba al elegir objetos
- El panel de objetos volvía a clasificar todo el catálogo en cada cuadro. Con 30.000 objetos instalados eran 60 milisegundos cada vez; ahora no llega a uno.
- Las imágenes de los lugares de Morón se preparan de a poco, sin frenar la pantalla.

## 0.9.6 - 2026-12-28

### Guías blancas al dibujar calles, como en Cities: Skylines 2
- **En las curvas** se ven los puntos por donde dobla la calle, unidos con líneas punteadas, con el largo de cada tramo y el ángulo.
- **El largo total y la pendiente** aparecen en el medio de la calle, sobre el mapa.
- **Al salir de otra calle o llegar a una,** una línea blanca la sigue y se ve el ángulo de cada lado. Si es de 90° se dibuja una escuadra.
- **Alinear con otras calles:** cerca de la prolongación de una calle, o a escuadra con su punta, el cursor se pega solo y aparece una línea fina con la distancia. Con Ctrl no se pega.
- **El lugar que va a ocupar la calle** se marca en azul: a los costados si va por el piso, y como sombra abajo si va en altura.
- **En la cuadrícula** se ve cuánto mide cada lado.
- Se apagan por separado en el panel de calles: «Guías blancas al dibujar» y «Alinear con otras calles».

### A tener en cuenta
- La calle que estás dibujando ahora se ve celeste en vez de verde. El círculo verde sigue marcando dónde se va a hacer el cruce.
- Si al dibujar el cursor se pega donde no querés, mantené Ctrl o apagá «Alinear con otras calles».

## 0.9.5 - 2026-12-28

### El multijugador ya no cuelga el editor
- **El mapa llega mucho más rápido.** En la prueba, con un mapa de 144 tiles y 2500 edificios, pasó de 88 segundos a 5.
- **El editor no se traba mientras llega.** Antes, con cada tanda de archivos volvía a leer todos los edificios del mapa. Ahora lee solo los que llegaron.
- **Viaja mucho menos por internet.** Las texturas de fachadas ya vienen adentro del programa, así que cada uno las arma en su computadora. Lo que se manda de ese mapa son 19 MB.
- **Lo que van editando no espera a los archivos.** El que abrió el mapa los manda por separado.
- **Cuando tu amigo agrega un edificio, se lee ese solo.**
- La ventana de Multijugador muestra cuánto falta con una barra, y al conectarse, cuántos megas del mapa llegaron. Mientras tanto se puede trabajar.

### También sin multijugador
- Al abrir un mapa grande, el editor rearma en pantalla solo los tiles a los que les faltaba algo, no todos.

### A tener en cuenta
- **Los dos con la 0.9.5.** Con una versión anterior en una de las dos partes se conecta igual, pero sigue lento.
- La velocidad se midió con dos editores en una misma máquina. Entre dos casas depende de cuánto suba el internet del que abre el mapa.
- Los objetos de mods que al otro le faltan siguen llegando de a uno y despacio, a propósito.

## 0.9.4 - 2026-12-28

### Fotos en los edificios: ahora se mueven las caras sobre la foto
- **Funciona como el editor UV de Blender.** La foto queda quieta y movés encima las caras que marcaste. En el edificio lo ves en el momento.
- **«Fotos en sus paredes»**, con el edificio elegido: hacés clic en una cara, con Mayús sumás más y con doble clic marcás la pared entera.
- **La foto** la elegís, la pegás con Ctrl + V o la soltás en la ventana. Entra con el doble de detalle que antes.
- **Para acomodarla:** arrastrás, estirás de los cuadraditos o usás las teclas de Blender (G mover, S tamaño, R girar, X o Y para un solo sentido, Mayús más fino, Esc cancelar). También podés mover punto por punto, girar 90° y espejar.
- **«Enderezar la foto»:** para las sacadas de costado. Ponés cuatro puntos en las esquinas del frente, con una lupa, y queda derecha sobre toda la pared.
- **La foto termina en la vereda.** Las paredes siguen un metro y medio bajo tierra, y esa parte ya no se come la planta baja.
- La forma del edificio no cambia nunca, solo sus imágenes.

### Unir caras en el editor 3D
- **«Unir las caras en una (F)»:** marcás varias caras que se tocan y están en la misma pared, y pasan a ser una sola grande. Sirve también desde las fotos.

### Probar el mapa en openOMSI
- El botón ya no queda apagado. El editor busca openOMSI solo: donde lo instaló Windows, en los accesos directos y en las carpetas de siempre.
- Si no lo encuentra, te pide el openomsi.exe una sola vez y lo recuerda. También está en Mapa → «Elegir openomsi.exe…».

### Arreglado
- **Rayas amarillas y marrones en el asfalto de los cruces.** El cruce repetía el borde de la calle, donde la textura tiene hojas y mugre del cordón. Ahora usa solo asfalto. Los cruces que ya tenías se limpian solos al abrir el mapa.
- La vereda de los cruces dobla la esquina sin dientes ni partes estiradas, también en las ochavas.

### A tener en cuenta
- El arreglo de la vereda en cruces ya hechos aparece cuando se rehacen. El del asfalto, no hace falta.
- En una calle con mucha pendiente puede asomar un poco de la parte de pared que va bajo tierra.
- «Unir las caras» no une caras con un hueco en el medio.
- La búsqueda de openOMSI no se pudo probar en una PC con Windows. Si no te lo encuentra, elegí el openomsi.exe a mano.
- Para jugar con un amigo, los dos con la misma versión.

## 0.9.3 - 2026-12-27

### Más lugares de Morón
- **Doce objetos nuevos, hechos mirando fotos y a medida:** la Universidad de Morón y la plaza que tiene abajo (con los juegos, el pasto y recorridos para la gente), el hospital, el cementerio (la entrada y las paredes, nada adentro para que no pese), la cancha, la entrada de la base aérea, los dos predios de la 216 (Morón y Libertad), la Tokio, una hamburguesería y la isla de la rotonda de Texalar.
- **«Poner todo en su lugar real»** ahora los pone también a ellos. Los que caen fuera de los tiles del mapa no se ponen. Se empareja solo el terreno de cada lugar, no todo alrededor.

### La calle de la rotonda va aparte
- La rotonda de Texalar es un objeto solo: la isla con el monumento, sin calle. La calle la hacés vos.
- **Si la querés hecha, hay un botón aparte: «Texalar: solo la calle de la rotonda»**, en Objetos → Morón. Pone alrededor un anillo de calle del editor, de tres carriles y una sola mano. Dibujás tus calles hasta él y se unen solas; las que ya pasaban por ahí las recorta y las une.

### Arreglado
- En las rotondas de dos o más carriles, en cada boca seguía de largo solo una parte de los carriles y los autos del resto se quedaban sin camino. Ahora siguen todos.

### A tener en cuenta
- La hamburguesería no lleva logo ni nombre de marca, y la cancha no lleva el escudo del club.
- Las alturas están sacadas a ojo de las fotos. Los predios van sin colectivos adentro.
- Si el botón de la calle recorta calles que ya estaban, pueden quedar con curvas para entrar al anillo. Queda más prolijo dibujarlas de nuevo hasta él.
- Los cruces de rotonda que ya tenías armados toman el arreglo cuando se rehacen.
- Para jugar con un amigo, los dos con la misma versión.

## 0.9.2 - 2026-12-27

### El centro de Morón
- **Cinco objetos nuevos, hechos mirando fotos reales y a medida del plano:** la municipalidad, la plaza San Martín (con el monumento, las fuentes, los juegos y la calesita), la catedral, la estación con sus andenes y locales, y la plaza La Roche.
- **Se ponen todos juntos en su lugar real con un botón:** Objetos → Morón → «Poner todo en su lugar real». El mapa tiene que tener su lugar en la Tierra. Empareja el suelo debajo y saca los edificios generados que estorban. Con deshacer una vez vuelve todo atrás.
- También se pueden poner de a uno, con un clic, desde Objetos → Morón. En el panel de costado, el botón está arriba de la lista de objetos.
- **La gente de OMSI camina por adentro:** hay recorridos en las dos plazas, y en los andenes, las escaleras y las veredas de la estación.
- Las dos plazas vienen también sin árboles, por si querés poner los tuyos.
- De noche se prenden las ventanas, los faroles y los locales.

### A tener en cuenta
- Las vías no vienen con la estación: dibujalas entre los dos andenes. La calle Municipalidad, entre la municipalidad y la plaza, tampoco.
- Los recorridos de la gente son circuitos de cada plaza: no se enganchan solos con las veredas de tus calles.
- Las alturas están sacadas a ojo de las fotos. La estación está como en las fotos, no con las obras. Los carteles de los locales son inventados.
- Para jugar con un amigo, los dos con la misma versión.

## 0.9.1 - 2026-12-27

### Pasos de cebra en las calles que dibujás a mano
- **Ya no se borran solos.** Si ponías las cebras y después dibujabas otra calle que tocaba ese cruce, el cruce se rehacía y las perdía. Ahora las conserva, y si todas las calles tenían, la calle nueva también la recibe.
- **«Pasos de cebra en todos los accesos» (en Tipos de carretera y cruces) ahora también vale en cruces muy juntos y en calles que se juntan en ángulo cerrado.** Ahí se ignoraba.
- «Rehacer los cruces de esta zona» también las conserva.

### Semáforos
- **Tampoco se borran más al seguir dibujando.**
- **Se pueden poner en los cruces del generador.** Antes no aparecía la opción. Está al elegir el cruce.
- **Herramienta nueva: Carreteras → Cruces → Semáforos.** Un clic en un cruce se los pone, otro clic se los quita. Anda en cruces comunes, unidos y del generador, y un círculo marca cuál vas a tocar.
- «Semáforos automáticos» (en Tipos de carretera y cruces) también vale ahora en los cruces unidos.

### A tener en cuenta
- Las cebras y semáforos que ya se habían borrado no vuelven solos: ponelos de nuevo.
- Al poner semáforos en un cruce del generador, pasa a ser uno común del editor y las veredas de las esquinas se dibujan un poco distinto. En las rotondas no se pueden poner.
- Para jugar con un amigo, los dos con la misma versión.

## 0.9.0 - 2026-12-27

### Pasos de cebra
- **En los cruces del generador ahora se pueden poner.** Antes, al elegir uno de esos cruces, la opción ni aparecía.
- **En los cruces unidos (varios cruces juntos) la casilla no hacía nada.** Ahora pinta la cebra, y el peatón tiene su camino y su semáforo si el cruce tiene luces.
- **Un clic y listo:** Carreteras, pestaña Cruces, «Paso de cebra». Un clic cerca de una esquina pone el de esa calle, y otro clic lo quita. A mitad de cuadra lo pone ahí, como antes. Mientras movés el mouse se ve dónde va a quedar.
- **En todo el mapa de una:** en esa misma herramienta hay botones para ponerlos en todos los cruces con semáforo, en todos los cruces, o quitarlos. Las calles de tierra quedan sin pintar. Se deshace de una sola vez.
- En las propiedades de cada cruce: «En todas las calles» y «En ninguna».
- El boulevard deja libre el paso de cebra.

### Giros
- En los cruces del generador con paso de cebra, el que dobla ya no sube la rueda al cordón. En el mapa de prueba había 34 roces y quedaron en 0.

### A tener en cuenta
- Los mapas ya hechos no cambian solos: los pasos de cebra los ponés vos con el clic o con el botón de todo el mapa.
- «Quitar todos» saca los de los cruces. Los de mitad de cuadra se quitan con un clic en cada uno.
- Para jugar con un amigo, los dos con la misma versión.

## 0.8.9 - 2026-12-26

### Agregar cosas a mano sobre las calles del generador
- **Boulevard sobre una calle del generador**: en los cruces del generador la punta ahora sí queda redondeada. En la 0.8.8 seguía cortada.
- **«Seguir a través de los cruces» ahora también pasa por los cruces del generador**, así el boulevard va por toda la avenida y no solo por una cuadra.
- **La dársena para girar a la izquierda se puede poner en los cruces del generador**, con sus flechas y su semáforo.
- **Una calle que dibujás hacia un cruce del generador, o que lo atraviesa, se une a él.** Antes quedaba encima, con el cordón cruzado.
- **Los mapas ya hechos se actualizan al abrirlos.** Avisa cuántos cruces cambió, se puede deshacer, y hay que guardar para que quede.

### Cruces
- El asfalto de los cruces con boulevard ya no repite los mismos parches en fila: es el liso de su calle.
- La punta del boulevard se acorta si le estorba a los que doblan.

### Cómo se probó
- Tres ruedas recorrieron todos los carriles de 854 mapas de prueba, unos 1195 km, con la misma regla de piso que usa openOMSI. En los cruces del generador no se cae.
- Quedan giros muy cerrados donde una rueda roza el cordón.

### A tener en cuenta
- Al poner una dársena o unir una calle, ese cruce del generador pasa a ser uno común del editor. Mantiene el semáforo y las sendas peatonales, pero las veredas de las esquinas se dibujan distinto.
- Las rotondas del generador siguen como estaban: ahí no se unen calles nuevas.
- Para jugar con un amigo, los dos con la misma versión.

## 0.8.8 - 2026-12-26

### El colectivo ya no se cae en los cruces
- **Los cruces que arma el generador de calles no tenían piso para el juego**: el colectivo se hundía hasta el terreno. Ahora se pisan como cualquier calle, también las puntas de las calles sin salida.
- **Los mapas ya hechos se arreglan solos al abrirlos** en el editor. No hay que volver a generar nada.

### Boulevares
- **El boulevard sigue por el medio de la bifurcación** hasta abrirse en el triángulo de pasto, sin cortarse, aunque sea finito.
- **Las puntas terminan redondeadas**, con su cordón alrededor, en todos los cruces: los dibujados a mano, los unidos y los del generador. Ya no quedan pedazos sueltos en el medio.
- **El pasto es el mismo de la vereda** cuando la calle tiene pasto en la vereda.
- Los boulevares de un mapa ya hecho se actualizan al abrirlo. Se puede deshacer, y hay que guardar el mapa para que quede.

### Dársena para girar a la izquierda
- **Ahora también se puede en los cruces de calles corridas** (las que no quedan justo enfrentadas), con sus flechas y su semáforo. Antes decía «hecha» y no hacía nada.
- **Le saca el lugar al boulevard**, y si no alcanza achica los carriles de la mano contraria. La avenida no se ensancha.
- **El círculo del cruce ya no se agranda** al poner la dársena: se puede volver a dibujar calles al lado.
- Si no entra o no hay calle para doblar, avisa por qué.

### Cruces
- **Cruces pegados a la vía**: la calle ya no termina en punta ni se retuercen las veredas al lado del paso a nivel.
- **Dos calles paralelas juntas**: el cordón entre las dos ya no ahoga la calle.
- Las veredas de los cruces unidos ya no quedan con dientes.

### A tener en cuenta
- El piso de los cruces se probó con la misma rutina que usa openOMSI para apoyar las ruedas, no manejando un recorrido entero.
- Si las veredas de las dos calles tienen anchos distintos, en la esquina de atrás puede quedar un escalón chico.
- Para jugar con un amigo, los dos con la misma versión.

## 0.8.7 - 2026-12-26

### Armar el mapa con un amigo, aunque tengan mods distintos
- **Si uno pone en el mapa una casa, un cartel o una calle de un mod que el otro no tiene instalado, al otro le llega sola**, con su modelo y sus texturas. Sirve para los dos lados.
- **Solo se pasa lo que está puesto en el mapa**, y de cada mod solo los archivos de ese objeto. El resto del mod no se manda.
- **Llega de a poco, de fondo**, para que no se tilde: un objeto por vez y con pausas. Lo que van editando va primero.
- **No toca nada de lo que tenés instalado.** Lo que llega se guarda en la carpeta de contenido de Open Agus, y si ya tenés un archivo con ese nombre queda el tuyo.
- La ventana de Multijugador dice cuántos faltan llegar y cuáles no tiene nadie.
- Se puede apagar con «Pasar los objetos de mods que uno tiene y al otro le faltan».

### A tener en cuenta
- **Los dos tienen que tener la 0.8.7.** Con versiones distintas no conecta, y avisa.
- Si usan complementos pagos, destilden esa opción: esos los tiene que comprar cada uno.
- Los colectivos y los autos del tráfico no se pasan, solo lo que se pone en el mapa.
- Se probó con dos editores en una misma máquina, cada uno con su OMSI y sus mods. Falta probarlo entre dos casas por internet.

## 0.8.6 - 2026-12-26

### Armar el mapa con un amigo (Archivo > Multijugador)
- **Tu amigo ve las mismas calles que vos.** Antes viajaba solo el mapa: las calles, cruces, edificios y paradas que crea Open Agus quedaban en la computadora del que los hizo, y al otro le faltaban. Ahora los archivos pasan solos de una computadora a la otra, con sus texturas y fotos.
- **Pueden trabajar los dos en la misma cuadra a la vez.** Antes, si los dos tocaban el mismo tile al mismo tiempo, a uno se le deshacía lo que había hecho. Ahora se junta el trabajo de los dos.
- **Si los dos cambian la misma calle o el mismo objeto**, queda lo del primero. Al otro le avisa y le guarda una copia de lo suyo.
- **Deshacer saca solo lo tuyo**, aunque tu amigo haya seguido trabajando en el mismo lugar.
- **La ubicación real del mapa también se comparte**, así los dos usan la misma foto satelital y pueden generar calles y edificios del mismo lugar.
- La ventana muestra cuántos archivos faltan llegar y **la lista de objetos de mods que le faltan a cada uno**.

### Arreglado
- Los dos programas podían darles el mismo número a dos objetos distintos, y uno de los dos se perdía.

### Cómo se usa
- Uno abre el mapa, va a Archivo > Multijugador, pone una contraseña y elige si es por la misma red o por internet. Le pasa al otro la dirección que aparece.
- El otro entra a la misma ventana, pega la dirección y la contraseña, y se conecta.

### A tener en cuenta
- **Los dos tienen que tener la 0.8.6.** Con versiones distintas no conecta, y avisa.
- Los objetos de mods no se envían: cada uno tiene que tenerlos instalados.
- El mapa lo guarda el que lo abrió. Los horarios y el tráfico también los edita solo él.
- Se probó con dos editores conectados en una misma máquina, con carpetas separadas. Falta probarlo entre dos casas por internet.

## 0.8.5 - 2026-12-26

### Nuevo: calles de una zona
- **Marcás un rectángulo en el mapa y el programa arma las calles reales de ahí adentro.** Está en Mapa > «Calles de una zona…» y en la barra de carreteras. También puede hacer el mapa entero.
- **Cada calle se mide en la foto satelital**: el ancho, si tiene boulevard y si es de asfalto, hormigón o tierra. Los carriles y el sentido salen de OpenStreetMap.
- **Antes de armarlas te muestra la lista**, y podés corregir cada calle: ancho, carriles, piso, boulevard y vereda, o sacarla. El punto de color dice de dónde salió el ancho: verde si lo midió en la foto, amarillo si la tapan los árboles y usó el ancho típico.
- No arma nada encima de las calles que ya tenés: las nuevas se unen a las tuyas. Todo se deshace con un solo paso.
- Si querés, usa los tipos de calle que ya pusiste en tu mapa, donde coincidan los carriles y el ancho.

### Texturas reales
- **Las calles y veredas ahora se hacen con fotos de superficies de verdad**: asfalto gastado y con bacheos, hormigón en losas con brea en las juntas, adoquín y tierra. La pintura se ve gastada donde pasan las ruedas.
- **Calles como las de acá**: cordón cuneta de cemento, vereda distinta en cada casa, pasto con vereda angosta en los barrios, doble línea amarilla en las avenidas, y calle de tierra sin cordón.
- El generador de mapas de siempre también las usa. Se puede apagar con «Fotos de superficies reales».

### Pasos a nivel y paradas
- **Barandas rojas y blancas para los peatones**, en zigzag en cada vereda y con la franja amarilla antes de la vía. Se ponen solas al hacer un paso a nivel y se pueden sacar. Los peatones caminan por adentro.
- **Garita del guardabarrera**, opcional.
- **Refugio de cemento**, como el de Av. Eva Perón en Morón: pintado y descascarado, o con el cemento a la vista.

### A tener en cuenta
- La medición se probó con 13 calles de Morón y Castelar: midió 12. Donde hay árboles o sombras conviene mirar la lista.
- Las texturas nuevas son de Poly Haven, con licencia libre (CC0).
- Falta probarlo adentro de OMSI.

## 0.8.4 - 2026-12-26

### Nuevo
- **La vista de juego ahora está en todas las herramientas**, no solo en las carreteras: objetos, lógica de juego, normas de tránsito, terreno, pintura y tiles.
  - Abajo queda una barra con todas las herramientas, siempre a la vista.
  - Arriba de la barra salen las tarjetas con imagen de la herramienta elegida, y a la izquierda sus ajustes.
  - El mapa ocupa toda la ventana.
- **Objetos por tipo**: edificios, árboles y plantas, carteles y calle, vehículos, paradas, cruces, todo lo demás, y formas y luces. Tiene buscador, favoritos y el botón para copiar un objeto del mapa.
- **Al seleccionar algo, sus propiedades salen en una ficha a la derecha**, sin achicar el mapa.
- En la barra también están: todo lo que hay en el mapa, los archivos instalados, las propiedades y volver al panel de siempre.

### Cómo se cambia
- Para ponerla: botón «Vista de juego», arriba del panel izquierdo de cualquier herramienta, o en el menú Ver.
- Para sacarla: el último botón de la barra de abajo. El panel vuelve como estaba.

### A tener en cuenta
- Los objetos se separan por el nombre y la carpeta. Los que no dicen qué son quedan en «Todo lo demás», y el buscador los encuentra igual.

## 0.8.3 - 2026-12-26

### Nuevo: boulevares
- **Boulevares con un clic** en las calles que ya tenés (Carreteras > Boulevares): finitos de cemento, finitos con pasto en el medio, con pasto, con baldosas, y anchos de ladrillo para poner una parada. Otro clic lo cambia y otro lo saca. También podés dibujar calles nuevas que ya salgan con boulevard, y ponerle árboles.
- **No ensanchan la avenida.** El lugar sale de los carriles o de las veredas, como elijas, y no se pierde ningún carril. La calle crece solo donde no alcanza con ninguno de los dos.
- **Dársena para girar a la izquierda.** Clic en la calle cerca del cruce: la dársena se saca del boulevard, con sus flechas, y el semáforo queda con flecha para el giro.
- **Relleno donde la calle se abre en dos.** Cuando el boulevard llega a una bifurcación, el hueco entre las dos calles queda como una isla con cordón. Se hace solo, y también con un clic entre las dos calles.
- **Paradas en el boulevard**: entran en los que son anchos, del lado de la puerta del colectivo.

### Nuevo: paradas y postes
- **Paradas de provincia**: «Parada segura» y techo de chapa sobre dos caños pintados.
- **Más postes**: columna en Y, columna curva, faroles de uno y tres globos, torre con reflectores, poste de madera con cable trenzado, media tensión, dos postes con transformador y poste de teléfono.

### Nuevo: fotos en los edificios
- **Pegar capturas.** Hacé una captura (Impr Pant, o Windows + Shift + S) y pegala con Ctrl + V en la ventana de fotos, o con el edificio seleccionado. También está en el clic derecho.
- **Varias fotos en la misma pared**, por capas: se suben, se bajan y se sacan.
- **Punto por punto**: cada esquina de la foto se mueve por separado.
- **Recortar y enderezar**: ponés cuatro puntos en las esquinas del frente y queda derecho aunque la foto esté sacada de costado.

### Arreglado
- A veces una parte de un cruce recién hecho no se veía hasta mover otra cosa.

### A tener en cuenta
- La dársena necesita un boulevard de unos 3 m para no tocar el ancho de la calle. En los finitos, la calle se ensancha un poco antes del cruce.
- Si después movés las calles de una bifurcación rellena, hacé otro clic en el hueco para que se rehaga.
- Desde esta versión, cada release trae imágenes de lo nuevo.

## 0.8.2 - 2026-12-26

### Arreglado
- **Open Agus queda separado del openMapper original.** Los dos usaban el mismo archivo `openmapper.exe` y la misma configuración, y era fácil terminar en el otro programa.
  - El programa ahora es **`OpenAgus.exe`**.
  - Tiene su propia configuración. La primera vez copia la que ya tenías: carpeta de OMSI 2, favoritos, teclas y ventanas.
  - La primera vez pone un acceso directo **«Open Agus»** en el escritorio. Los accesos directos que tenías de Open Agus pasan a apuntar al nuevo.

### A tener en cuenta
- Si actualizás desde una versión anterior, el cambio de nombre se hace solo al abrirlo.
- Si tenés instalado el openMapper original, no se toca: es otro programa y se actualiza por su cuenta.

## 0.8.1 - 2026-12-25

### Nuevo
- **El programa ahora se llama Open Agus**: editor de mapas para openOMSI y OMSI 2, basado en openMapper. El nombre está en la ventana, en la pantalla de inicio, en «Acerca de» y en los textos.
- **Logo e icono propios.**
- **La página de GitHub está en español**, con qué suma Open Agus, cómo instalarlo y los créditos.

### A tener en cuenta
- El archivo se sigue llamando `openmapper.exe`, y el `.zip` también, para que las versiones que ya tenés instaladas se actualicen solas.
- La carpeta «openMapper» del contenido tampoco cambia: ahí están las calles, los cruces y los edificios de tus mapas.

## 0.8.0 - 2026-12-25

### Nuevo
- **Vista de juego para las carreteras.** Un panel abajo, como en un juego de ciudades: las calles y las herramientas en una fila, tarjetas con foto para elegir, y el mapa ocupa el resto de la ventana.
  - Se activa con el botón **«Vista de juego»**, arriba del panel «Carreteras». Para volver, tocá **«Volver al panel de siempre»**. El editor se acuerda de cuál usás.
  - Tiene favoritos, calles, avenidas, peatonales, vías, puentes y túneles, cruces, barreras, paradas, postes, sentidos y reemplazar.
  - «Ver todas» muestra varias filas. Con clic derecho en una calle la marcás como favorita.
  - A la izquierda quedan los ajustes que más se usan. «Todos los ajustes» muestra el resto.
  - «Propiedades» muestra u oculta el panel de la derecha.
- **El sentido de las calles a la vista.** Hay flechas en cada carril mientras dibujás una calle, en las que tenés seleccionadas y en las que están cerca del cursor. Azul es doble mano y naranja es una mano. Se saca con «Ver el sentido de las calles».

### Arreglado
- El botón para cambiar el sentido y el reemplazo de calles leían al revés el sentido de las calles puestas en espejo.

## 0.7.9 - 2026-12-25

### Nuevo
- **Una barrera larga**: en «Paso a nivel» hay un tipo nuevo, con un solo brazo que cruza toda la calle en vez de dos que se juntan en el medio.
- **Barreras también a la salida de las calles de una mano**, para que el paso quede cerrado de los dos lados. Se saca con la casilla «De los dos lados».

### Arreglado
- **Las barreras se pueden poner cerca de un cruce.** Antes el editor no dejaba. Ahora el paso a nivel llega justo hasta el cruce y la barrera se acomoda. Si la vía pisa el borde del cruce, el editor achica esas esquinas para hacerle lugar.
- **La entrada de los túneles.** En muchas calles colgaba una pared de tierra que tapaba la entrada, porque el editor no reconocía toda la calle. Ahora queda abierta de lado a lado. Los túneles que ya tenés se arreglan solos al abrir el mapa.
- Entre dos vías pegadas ya no se ve asfalto roto: el piso del paso a nivel va de una a la otra.
- Al cruce de una vía muy cerca de una esquina, la calle ahora sube hasta los rieles si hay lugar.

### A tener en cuenta
- Para cambiar las barreras que ya pusiste, elegí el tipo y hacé clic de nuevo encima de cada una.
- Si la vía pasa por el medio del cruce, el paso a nivel sigue sin poderse hacer.

## 0.7.8 - 2026-12-25

### Arreglado
- **Edificios de una zona, desde una carpeta tuya**: si elegías una carpeta de tu OMSI 2 original y en openOMSI había otra con el mismo nombre, el editor leía la de openOMSI. Ahora usa exactamente la que elegís, y la ventana muestra la ruta completa.
- Al volver a tocar «Una carpeta de mis objetos…», se abre en la carpeta que habías elegido.
- También podés elegir la carpeta Sceneryobjects entera de OMSI 2.
- Si elegís una carpeta que el editor no puede usar, el aviso te dice dentro de cuál tiene que estar.

## 0.7.7 - 2026-12-25

### Nuevo
- **Reemplazar una calle por otra con un clic.** Hay un botón nuevo arriba, **«Reemplazar calles»** (también con Shift+C o en el panel de Carreteras). Elegís la calle nueva en el catálogo y hacés clic en las que querés cambiar.
  - **Clic**: cambia la calle de cruce a cruce. **Shift + clic**: toda la avenida, pasando los cruces. En el panel también podés elegir que cambie solo el tramo donde hacés clic.
  - **Ctrl + clic** en una calle del mapa la toma como la nueva, sin buscarla en el catálogo.
  - Antes de hacer clic se ve en azul lo que va a cambiar, y abajo el ancho de antes y el de después.
  - Se mantienen el recorrido, las alturas, los puentes y túneles y el sentido de las calles de una mano. Lo que está en la vereda se corre con el cordón, y los cruces se rehacen con el ancho nuevo. Se deshace en un solo paso.
- **Edificios de una zona, sacados de una carpeta tuya.** En «Edificios de una zona» elegís **«Una carpeta de mis objetos…»** y todos los edificios salen de esa carpeta de Sceneryobjects (y de las que tenga adentro), sin mezclar con otros.
  - Para cada edificio busca el objeto que mejor va en ancho, fondo y altura, lo pone con el frente a la calle, pegado al de al lado, y trata de no repetir el mismo.
  - Lo que no es un edificio (bancos, árboles, carteles, partes de calle) no lo usa.
  - El programa se acuerda de la carpeta.

### Arreglado
- Al cambiar el tipo o los carriles de un solo tramo de calle, a veces una de las puntas quedaba sin la transición de ancho.

### A tener en cuenta
- Los objetos de OMSI no se pueden estirar: si en la carpeta no hay nada de la medida de un edificio, ese lugar queda vacío y la ventana te dice cuántos fueron.
- El frente de cada objeto se reconoce solo, por las puertas y ventanas. En la prueba acertó 85 de 90. Si los tuyos salen de espaldas, en la misma ventana se elige el lado.
- Una calle con estaciones de Metrobus no se reemplaza hasta que saques las estaciones, y las dársenas quedan como estaban.

## 0.7.6 - 2026-12-25

### Nuevo
- **54 frentes más, casi todos de negocios, talleres, galpones y fábricas**. Ahora hay **453**, y 394 salen de fotos reales de Buenos Aires.
  - **37 negocios**: gomerías, repuestos, pinturerías, kiosco, verdulería, panadería, fábrica de pastas, cerrajería, bar, peluquería y locales con persiana, de una y dos plantas.
  - **15 galpones y fábricas**: la fábrica de ladrillo de Haedo, la del techo en serrucho y el portón a rayas de Caseros, un depósito de Sáenz Peña, talleres de Devoto y José Ingenieros, un galpón de chapa y depósitos con portones.
  - Una planta baja y un piso de departamentos.
- **Los nuevos aparecen más seguido** en los negocios y galpones, para que las avenidas y las zonas de fábricas se repitan menos.
- **También en los que ya pusiste**: al abrir el mapa, los edificios del editor toman solos los frentes nuevos. Quedan en el mismo lugar y no tenés que hacer nada. Los que tienen una foto tuya no se tocan.

### A tener en cuenta
- Los portones de garaje vuelven a cambiar de lugar. Si ya habías puesto entradas de garaje, algunas van a quedar corridas.
- El programa pesa unos 3 MB más, y los edificios usan siete texturas en lugar de seis.
- Tapé marcas, teléfonos y carteles de venta, y saqué autos y gente, así que en algunos frentes se nota un retoque de cerca. En cinco frentes la persiana estaba tapada por un grafiti o un árbol y puse la de otra foto. En algunos quedaron cables o ramas.
- Las fotos nuevas son de Bastian Greshake Tzovaras (Panoramax Argentina, CC BY-SA 4.0) y de Just a Man (Wikimedia Commons, CC BY 4.0). Los créditos están en `barrio_autores.txt`, junto a las texturas: si compartís el mapa, dejá ese archivo.

## 0.7.5 - 2026-12-25

### Nuevo
- **Casi el doble de frentes**: había 208 y ahora hay **399**.
  - **191 son frentes reales nuevos**, sacados de fotos de Luján y San Isidro. En total hay 340 de fotos y los 59 repintados de antes.
  - Son 112 casas de una y dos plantas, 14 negocios, 10 fábricas y galpones, y 55 plantas bajas y pisos de departamentos.
- **Los edificios de departamentos cambiaron mucho**: antes había muy pocos modelos. Ahora tienen balcones, ladrillo a la vista, cocheras y halls de entrada de edificios de verdad, y muchas veces la planta baja y los pisos son del mismo edificio.
- **También en los que ya pusiste**: al abrir el mapa, los edificios del editor toman solos los frentes nuevos. Quedan en el mismo lugar y no tenés que hacer nada. Los que tienen una foto tuya no se tocan.

### Arreglos
- En los edificios de tres o cuatro pisos, los pisos de arriba salían demasiado altos. Ahora tienen una altura normal.

### A tener en cuenta
- Los portones de garaje vuelven a cambiar de lugar. Si ya habías puesto entradas de garaje, algunas van a quedar corridas.
- El programa pesa unos 6 MB más, y las casas usan seis texturas en lugar de cuatro.
- Les saqué autos, gente, postes y marcas, así que en algunos frentes se nota un retoque de cerca. En algunos quedaron cables o ramas.
- Las fotos nuevas son de Bastian Greshake Tzovaras (Panoramax Argentina, licencia CC BY-SA 4.0). Los créditos están en `barrio_autores.txt`, junto a las texturas: si compartís el mapa, dejá ese archivo.

## 0.7.4 - 2026-12-25

### Nuevo
- **Más de 200 frentes de edificios**: había 35 y ahora hay **208**.
  - **149 salen de fotos reales** de casas, negocios, galpones y departamentos. Los nuevos son de La Plata, Luján y Boulogne, fotografiados desde la calle.
  - Los otros **59 son esos mismos frentes con la pared pintada de otro color**.
  - Hay casas con teja, casonas viejas, chalets, dúplex, cocheras, monoblocks, ferretería, gomería, pollajería, verdulería, kioscos, panadería, locales con persiana y galpones.
- **También en los que ya pusiste**: al abrir el mapa, los edificios del editor toman solos los frentes nuevos. Quedan en el mismo lugar y no tenés que hacer nada. Los que tienen una foto tuya no se tocan.
- Los negocios de dos pisos ahora pueden ser una sola foto entera, con su planta alta de verdad.

### A tener en cuenta
- En un mapa con miles de casas los frentes se siguen repitiendo, pero mucho menos que antes.
- Los portones de garaje vuelven a cambiar de lugar. Si ya habías puesto entradas de garaje, algunas van a quedar corridas.
- El programa pesa unos 6 MB más, y las casas usan cuatro texturas en lugar de dos.
- Les saqué autos, gente, postes y marcas, así que en algunos frentes se nota un retoque de cerca.
- Las fotos nuevas son de Bastian Greshake Tzovaras (Panoramax Argentina, licencia CC BY-SA 4.0). Los créditos están en `barrio_autores.txt`, junto a las texturas: si compartís el mapa, dejá ese archivo.

## 0.7.3 - 2026-12-24

### Nuevo
- **Frentes de verdad**: las casas, negocios, fábricas y edificios que hace el editor ahora llevan fotos reales de Buenos Aires, en lugar de los frentes dibujados.
  - Son **30 frentes**: 13 casas, 7 negocios, 4 fábricas y galpones, y el resto pisos altos, departamentos y oficinas. Hay de Morón, Ciudadela, Castelar, Laferrere, Caseros, Versalles, Villa Real y otros lugares. Además, 5 están repetidos con otro color de pared.
  - Cada edificio elige solo el que le va según su ancho y sus pisos. No quedan dos iguales pegados.
  - De noche se prenden las ventanas y las vidrieras.
  - Las medianeras son de ladrillo, revoque o chapa, con alguna ventana al fondo.
- **También en los que ya pusiste**: al abrir el mapa, los edificios del editor cambian solos sus frentes viejos por los nuevos. Quedan en el mismo lugar y no tenés que hacer nada.
  - La primera vez puede tardar un rato. Podés seguir trabajando, y un aviso te dice cuándo terminó.
  - Los edificios a los que les pusiste una foto tuya no se tocan.

### Mejorado
- Los galpones y fábricas grandes que figuraban con 3 m de alto ahora tienen entre 5 y 7 m.
- Cuando cambian muchos archivos de golpe, el editor los vuelve a leer más rápido.

### A tener en cuenta
- En un mapa con miles de casas, los mismos frentes vuelven a aparecer cada tanto.
- Los portones de garaje cambian de lugar con los frentes nuevos. Si ya habías puesto entradas de garaje, algunas van a quedar corridas.
- Las fotos son de Wikimedia Commons, con licencia libre. Los autores están en `barrio_autores.txt`, junto a las texturas: si compartís el mapa, dejá ese archivo.

## 0.7.2 - 2026-12-24

### Nuevo
- **Edificios pegados a la calle** (Edificios de una zona): con la casilla **Pegados a la calle**, cada edificio se endereza con su calle, su frente va sobre la línea de la vereda y los vecinos quedan pared con pared. Viene marcada; si la sacás, aparecen como antes.
  - **hasta 12 m**: el que está más lejos de la calle que eso se queda en su lugar, como una escuela o una fábrica en su terreno. Podés cambiar la distancia.
  - El que está detrás de otro solo se endereza.
- **Pegar a la calle los que ya están**: un botón en la misma ventana para los edificios que ya pusiste. Marcás la zona y lo apretás.
  - Mueve solo los edificios que hizo el editor. No agrega ni saca ninguno, y los demás objetos no se tocan.
  - Si ya tenían entradas de garaje, las vuelve a poner frente a cada portón.
  - Se deshace en un solo paso.

### Mejorado
- **El panel de Carreteras se desplaza**: las opciones tienen su propia barra, y la lista de tipos de calle queda siempre a la vista debajo.
  - Arrastrá la línea que las separa para darle más lugar a una o a otra. Con doble clic vuelve a como estaba.
  - El panel de Objetos funciona igual.

### A tener en cuenta
- En esquinas muy cerradas, donde no entran todos, algunos edificios se quedan donde estaban.

## 0.7.1 - 2026-12-24

### Nuevo
- **Todas las líneas de Buenos Aires** (Mapa > Tracks GPS para calcar > **Todas las líneas de Buenos Aires…**): la lista completa de Capital y Gran Buenos Aires que tiene OpenStreetMap.
  - Buscás por **número, empresa o lugar**: `236`, `257 580 582`, `Morón`. Da igual si ponés los acentos o no.
  - Las que pasan por tu mapa llevan una marca verde, y con una casilla ves **solo esas**.
  - Elegís líneas enteras, o abrís una y elegís ramal por ramal, ida o vuelta. También podés elegir todas las de la lista.
  - Los recorridos elegidos aparecen en la lista de tracks, para calcarlos, compararlos con tus calles o construirlos como siempre. Hasta 300 por vez.
- **Lista de tracks con muchos recorridos**: ahora se desplaza, y tiene botones para mostrar, ocultar o quitar todos. Con más de seis, hacé clic en el nombre de uno para ver sus botones.

### Mejorado
- Una calle por la que pasan varias líneas se dibuja una sola vez, y lo que está muy lejos no se dibuja: así muchos recorridos juntos pesan menos.

### A tener en cuenta
- La primera vez, la lista puede tardar un minuto o dos. Después queda guardada una semana.
- Los números municipales (del 500 en adelante) se repiten entre partidos: por eso podés ver más de una 501.
- Si una línea o un ramal no está cargado en OpenStreetMap, no aparece.

## 0.7.0 - 2026-12-24

### Corregido
- **Los paradores salían blancos.** Los colores de andenes, refugios, postes de parada y postes de luz (amarillo, ámbar, gris oscuro, marrón) no se veían: ahora están dentro de las texturas y se ven bien.
- **El nombre de la parada** salía en letra clara y fina. Ahora va en el color que corresponde y con trazo más grueso.
- **Lo que ya tenés puesto se arregla solo** al abrir el programa, sin mover ni rehacer nada.

### Mejorado
- **Buscar líneas de colectivo** (Mapa > Tracks GPS para calcar > Línea):
  - Podés buscar varias juntas: `257 580 582`, o con comas.
  - Si una línea **no pasa por tu mapa**, te dice a cuántos kilómetros pasa y muestra sus recorridos, en vez de no encontrar nada. Con un botón los podés traer igual.
- **Traer calles de OpenStreetMap**: en **Solo las líneas** también podés separar los números con espacios, y avisa cuáles no pasan por el mapa.

### A tener en cuenta
- Si ya pasaste el mapa a otra computadora o lo subiste, copiá de nuevo las carpetas `Stops` y `Poles` de `Sceneryobjects\openMapper` después de abrir esta versión.

## 0.6.9 - 2026-12-24

### Nuevo
- **Cambiar el sentido de las calles con un botón por tramo.** Herramienta Calles > **Sentido de las calles**: cada tramo, de cruce a cruce, muestra un botón con la flecha del sentido de los autos. Un clic lo va cambiando: **mano única, al revés, doble mano**.
  - Azul es doble mano y naranja es mano única, hacia donde apunta la flecha.
  - Los cruces de las puntas **se rehacen solos**, con los giros que corresponden al sentido nuevo.
  - Con **Seguir a través de los cruces** cambia la avenida entera mientras sea la misma calle.
- También está en el panel de una calle seleccionada, debajo de Carriles: **Al revés** y **Doble mano**.
- La calle conserva el ancho, los carriles, las veredas y las filas de objetos.

### A tener en cuenta
- Las líneas ya pintadas en el asfalto no cambian: si la calle tiene doble línea amarilla en el medio, la sigue teniendo.
- Si un recorrido de colectivo ya armado pasaba en contra del sentido nuevo, hay que rehacer ese tramo del recorrido.
- En una calle con corredor de Metrobus, primero hay que sacar el corredor.

## 0.6.8 - 2026-12-24

### Nuevo
- **Postes de luz y postes con cables a lo largo de las calles**, con un clic. Herramienta Calles > **Postes de luz y de cables**: elegís el modelo, hacés clic de un lado de la calle y pone la fila pareja de cruce a cruce.
  - **Cinco modelos propios**: luminaria con brazo, luminaria con dos brazos (para bulevares), farol, poste de madera con cables y poste de hormigón con cables.
  - Los cables **cuelgan solos de poste a poste**, cruzan la esquina y **siguen al poste** cuando lo movés. Si borrás uno, se unen los vecinos.
  - Pueden ir del lado donde hacés clic, de los dos lados, alternados o en el medio.
  - Se elige la altura, la distancia entre postes, la distancia al cordón, el largo del brazo y la luz: **blanca (LED) o naranja (sodio)**. De noche iluminan la calle.
  - Los postes de cables pueden llevar luminaria y un transformador.
  - Con **Seguir a través de los cruces** hace toda la avenida de una sola vez.
  - Con **Sacarlos**, un clic quita los de ese tramo. Poner otra fila en el mismo lugar reemplaza la anterior.
  - Con dos o más postes de cables seleccionados aparece el botón **Colgar cables entre los postes seleccionados**.
- Esquivan bocacalles y paradas de colectivo de openMapper, y no se ponen dentro de los túneles. Los postes de cables tampoco van sobre los puentes.

### A tener en cuenta
- Cada fila se deshace en un solo paso.

## 0.6.7 - 2026-12-24

### Nuevo
- **Vista bajo tierra**, para editar túneles y bajos niveles. Se activa con **Shift+U**, desde el menú **Ver** o en las opciones de la herramienta Calles.
  - El suelo y las calles de arriba quedan como un velo, y los túneles se ven **sin el techo**, sobre fondo oscuro.
  - Los clics pasan de largo lo de arriba: podés seleccionar, mover y seguir dibujando la calle de abajo como si estuviera en la superficie.
  - El corte sigue solo al túnel más cercano al centro de la vista, o a la calle que tengas seleccionada. Si estás dibujando bajo tierra (con Re Pág / Av Pág), sigue a esa profundidad.
  - También podés elegir a mano a qué profundidad cortar.

### A tener en cuenta
- Mientras está activa, lo que quedó por encima del corte no se puede seleccionar: apagala con Shift+U para volver a la vista normal.
- Es solo una ayuda del editor: no cambia nada del mapa.

## 0.6.6 - 2026-12-24

### Nuevo
- **Cuatro modelos de parador como los reales**, hechos a partir de fotos. Están primeros en la lista **Modelo**, tanto en la parada de colectivo como en el corredor de Metrobus:
  - **Tipo Juan B. Justo**: pórticos oscuros que se curvan atrás, techo ámbar, franja con el nombre, vidrio con dibujo, asientos individuales y baranda.
  - **Tipo Juan B. Justo, cerrado**: lo mismo, con columnas inclinadas al frente, planchuelas onduladas, puertas y molinetes.
  - **Tipo Gaona (Morón)**: con malla metálica negra atrás.
  - **Tipo 9 de Julio**: techo y fondo de vidrio verde.
- Todos llevan el borde de goma amarilla del lado de los colectivos y miden lo mismo que antes: no le sacan carriles a la avenida.
- **El poste con el dibujo del bus se puede sacar** con una casilla, en cualquier modelo de andén y en el refugio. Los cuatro modelos nuevos vienen sin el poste, como los reales. Si cada colectivo tiene su lugar (A, B, C), la letra pasa a una placa en la columna.
- Color nuevo: **Ámbar**.

### A tener en cuenta
- Son modelos propios inspirados en los reales, sin logos ni marcas.
- Los paradores que ya pusiste quedan como están: para cambiarlos, sacalos y ponelos de nuevo.

## 0.6.5 - 2026-12-24

### Mejorado
- **Texturas nuevas, al doble de resolución o más**, en todo lo que arma el editor:
  - **Puentes**: hormigón con las marcas del encofrado, manchas y poros; vigas de acero con remaches en relieve, pintura gastada y óxido en las uniones; ladrillos cada uno de su tono, con la junta hundida; barandas con forma de caño.
  - **Túneles**: azulejos con brillo y bisel, franja azul, chorreaduras y hollín; techo de hormigón ahumado.
  - **Semáforos**: carcasas con desgaste y polvo, columnas de acero galvanizado y lentes con más definición.
  - **Pasos a nivel**: losas con estrías antideslizantes, marco de acero, riel pulido, y barreras y carteles con lámina reflectante gastada.
- **Lo que ya tenías hecho se actualiza solo** al abrir el programa: no hay que rehacer puentes, túneles, semáforos ni cruces.
- Si a alguna de esas texturas la editaste vos, queda como la dejaste.

### A tener en cuenta
- Si ya pasaste el mapa a otra computadora o lo subiste, copiá de nuevo las carpetas `texture` de `Splines\openMapper` y `Sceneryobjects\openMapper`.

## 0.6.4 - 2026-12-24

### Nuevo
- **Metrobus por el medio de la avenida.** Seleccioná la calle y tocá "Metrobus por el medio".
  - Queda un carril solo para colectivos por mano, con cordón que los separa de los autos y "SOLO BUS" pintado.
  - Si hay boulevard, ocupa su lugar. Si no, usa el carril de adentro que ya existe: una avenida de 3 y 3 queda con 2 y 2 para autos y 1 y 1 para Metrobus. **Las veredas no se mueven.**
  - Va de cruce a cruce o a lo largo de toda la avenida. Con otro botón se quita y la calle vuelve a ser la de antes.
- **En los cruces** los colectivos siguen derecho por su carril, los autos no pueden doblar cruzando el corredor y el Metrobus tiene su propio semáforo, que cambia junto con el de la avenida. Los giros se pueden habilitar a mano en los carriles de cada cruce.
- **Estaciones con un clic** (herramienta de calles, "Estación de Metrobus"):
  - **En la esquina, una de cada lado del cruce**, como en la avenida San Martín: antes o después del cruce, con la senda peatonal para llegar.
  - **Los andenes son finos (2 m) y no sacan ningún carril**: los del Metrobus se corren apenas para el otro lado y entran todos.
  - Un solo parador, dos enfrentados, o uno en el medio para colectivos con puerta a la izquierda.
  - De 1 a 4 colectivos, con paradas A, B, C, y un segundo carril para pasar si querés.
- **Cinco modelos de parador**: techo recto, techo curvo, paraguas, módulos separados y estación cerrada de vidrio, en cinco colores. Sirven también para las paradas del costado.
- **Parada del costado en el carril de afuera**: ese carril termina en el parador y la vereda queda entera.

### Cambios
- Los textos nuevos del editor salen en español e inglés. Los demás idiomas conservan lo que ya tenían traducido.

### A tener en cuenta
- Una avenida de dos carriles por mano sin boulevard queda con uno para autos. Si preferís que conserve los dos y se ensanche, apagá "Achicar la calle y dejar las veredas" antes de tocar el botón. Con un boulevard de unos 6 m quedan los dos.
- Lo que estaba plantado en el boulevard se saca. Con deshacer vuelve.
- El semáforo del Metrobus no tiene una fase propia: abre junto con el de los autos que siguen derecho.

## 0.6.3 - 2026-12-24

### Nuevo
- **Paradas propias al costado de la calle.** En la herramienta de calles, tildá "Parada al costado de la calle" y hacé clic del lado donde va. Hay tres:
  - Poste con cartel.
  - Refugio con techo, banco, vidrios y plano.
  - **Parador de Metrobus**: andén elevado con rampas, techo largo, bancos, barandas, franja amarilla, luces y tótem.
- El nombre que escribís aparece en el techo y en el cartel. La parada ya queda lista para el horario, con lugares donde espera la gente, parada y sentada.
- El parador puede ser de 1 a 4 colectivos, y cada lugar puede ser una parada aparte (A, B, C) para repartir las líneas.
- Podés ponerla **sobre el carril** o **en una dársena**, que se corta sola en la vereda para que los demás pasen. También una de cada lado con un solo clic.
- Cinco colores: amarillo, azul, rojo, verde y blanco. Se adapta a curvas y pendientes.
- **Paradas desde OpenStreetMap con estos modelos**: poste o refugio según lo que diga el mapa, o todas iguales.
  - "Solo las líneas": escribí 236 y trae solamente las paradas y los recorridos de esa línea.
  - "Solo las paradas": las pone en un mapa que ya tiene las calles hechas, sin construir nada más.

### Mejorado
- **Pasos a nivel**: la vereda, el cordón y el boulevard bajan y quedan a la misma altura que la calle y las losas. Los que ya tenías hechos se arreglan con un clic encima con la misma herramienta.

### A tener en cuenta
- Las paradas de una línea salen solo si alguien cargó ese recorrido con sus paradas en OpenStreetMap.
- Si después movés la calle, borrá la parada y volvé a ponerla.

## 0.6.2 - 2026-12-24

### Nuevo
- **Pasos a nivel con barreras, luces y campana.** En la herramienta de calles, tildá "Paso a nivel" y hacé clic donde se cruzan una calle y una vía.
  - La calle sube sola hasta los rieles, se ponen losas entre ellos y se pintan las líneas de detención.
  - Cuando viene un tren titilan las luces, suena la campana, bajan las barreras y los autos esperan. Se abre cuando terminó de pasar.
  - Hay cuatro tipos: media barrera, barrera completa, solo luces y campana, o solo la cruz.
  - Sirve con vía simple o doble, en diagonal y en curva.
  - Podés elegir desde cuántos metros avisa el tren y cuántos segundos titilan las luces antes de que baje la barrera.
- "Ponerlos en todo el mapa" hace uno en cada lugar donde una calle y una vía se cruzan a nivel del suelo.
- Otro clic sobre uno hecho lo rehace con lo que elegiste. Con Supr se quita, y la calle y la vía vuelven a quedar enteras.

### A tener en cuenta
- Hace falta que pasen trenes por esa vía (con horario o manejados por vos): sin trenes queda siempre abierto.
- Si después movés la calle o la vía, quitá el paso a nivel antes y volvé a ponerlo.
- No se puede donde la vía corta la calle a menos de 30 grados, ni pegado a un cruce.

## 0.6.1 - 2026-12-24

### Nuevo
- **Los puentes y túneles de OpenStreetMap se arman solos.** Al traer las calles, lo que ahí figura como puente pasa por arriba y lo que figura como túnel, por abajo, con sus rampas, columnas, muros y luces.
  - Un puente sobre un arroyo queda a nivel, con el terreno rebajado debajo.
  - Una calle que pasa por abajo de un puente ferroviario corto baja en un bajo nivel y la vía no se mueve. Bajo un viaducto largo la calle no se toca.
  - Las calles que se juntan en una rampa llegan todas a la misma altura.
  - Se puede apagar en la ventana de OpenStreetMap con "Puentes y túneles".
- El generador de mapas ahora también les pone puente, muros o túnel a las calles que ya subía o bajaba.
- **Tres estilos más de puente:** cajón de hormigón con pasamanos, reticulado de acero y ladrillo.
- Los cruces unidos que quedan en altura tienen baranda en todo el borde y están cerrados por abajo.

### Arreglado
- Los cruces en altura dejaban ver el cielo por debajo de las veredas.

### A tener en cuenta
- Las alturas son calculadas (6,8 m sobre una calle, 7,6 m sobre una vía), porque OpenStreetMap no trae la medida real.
- Un viaducto ferroviario largo sigue quedando en el suelo.

## 0.6.0 - 2026-12-23

### Nuevo
- **Bajo nivel y túneles.** Con la herramienta de calles, Av Pág baja el final de la calle por debajo del suelo, con las mismas rampas que los puentes.
  - Hasta 6,4 m de profundidad la calle va entre muros, a cielo abierto y con barandas arriba. Más abajo es un túnel, con bocas, azulejos y luces. Podés cambiar esa profundidad.
  - El terreno se abre solo donde la calle va entre muros. Arriba del túnel queda como estaba, para poner calles y edificios.
  - Donde otra calle o una vía pasa por arriba del bajo nivel, se le arma sola la losa con barandas.
  - Mientras dibujás ves la profundidad, la pendiente y la altura libre bajo lo que pasa por arriba, en rojo si no entra un colectivo.
- También sirve con una calle que ya está hecha: en "Altura y puente" poné un número menor que 0 y tocá "Llevar este tramo a esa altura".

### Arreglado
- Al mover o doblar un puente, el terreno subía con él y lo tapaba por debajo.
- Al seguir dibujando desde la punta de un puente recién hecho, la calle podía arrancar desde un corte del medio.

### A tener en cuenta
- Un cruce adentro de un bajo nivel o de un túnel todavía no se arma con muros: conviene hacerlo a nivel del suelo.
- Si después cambiás la altura del terreno al lado de los muros, tocá "Rehacer las columnas" y los muros se acomodan.

## 0.5.9 - 2026-12-23

### Arreglado
- **Las actualizaciones ahora se instalan solas.** Antes el programa buscaba una sola vez, al abrirlo, y si fallaba no avisaba nada.
  - Busca al abrir y cada media hora mientras esté abierto. Si falla, vuelve a probar a los 5 minutos.
  - Baja la versión nueva mientras trabajás y te muestra el porcentaje abajo a la derecha. No te corta lo que estás haciendo: se usa la próxima vez que abras el programa, o al tocar "Reiniciar ahora".
  - Si GitHub no contesta por demasiadas consultas, la busca por otro camino.
  - Funciona aunque el antivirus revise las conexiones.
  - Las descargas lentas ya no se cortan a los 5 minutos.
- En Ayuda, "Actualizaciones…", podés elegir que se instale sola, que te la ofrezca o que no busque nunca.

### A tener en cuenta
- Esta versión hay que bajarla a mano una vez. Desde acá se actualiza sola.
- Si alguna vez tocaste "No ofrecer más actualizaciones", eso queda guardado: cambialo en esa ventana.

## 0.5.8 - 2026-12-23

### Nuevo
- **Calles en altura y puentes.** Con la herramienta de calles, Re Pág y Av Pág suben o bajan el final de la calle que estás dibujando, en pasos de 1, 2,5, 5 o 10 m.
  - Hasta 3 m se arma un terraplén; más arriba, un puente. Podés cambiar esa altura o forzar una de las dos cosas.
  - Hay tres tipos de puente: vigas de hormigón, losa fina con barandas y vigas de acero.
  - Las columnas y los estribos se ponen solos. Las columnas esquivan las calles y las vías de abajo, y se acomodan si movés el puente o si después dibujás una calle por debajo.
  - Mientras dibujás ves la altura, la pendiente máxima y el espacio libre sobre la calle de abajo. Se ponen en rojo si la rampa es muy empinada o si no pasa un colectivo.
  - Una calle que pasa por arriba de otra no arma cruce.
- **Subir una calle que ya está hecha.** Seleccionala y abrí "Altura y puente": elegís la altura y "Subir este tramo" hace las rampas de los dos lados. "Volver al suelo" la baja.
- **"Ponerle puente" y "Quitar el puente"** en los tramos seleccionados, sin cambiarles la altura.

### A tener en cuenta
- El tablero es parte de la calle: si la movés, la doblás o le agregás carriles, el puente la sigue.
- Un cruce arriba de un puente se arma con barandas y tablero. En los de varios puntos (calles que entran muy juntas) todavía falta la parte de abajo.
- Los terraplenes no tapan las calles de al lado, pero tampoco tienen muro de contención.

## 0.5.7 - 2026-12-23

### Mejorado
- **Una calle nueva entra al cruce donde vos apuntás, no siempre al centro.** Tanto si la empezás en un cruce como si la terminás ahí.
  - Al pasar el mouse por un cruce ves un aro blanco en el centro y un punto naranja donde se va a unir la calle. Dentro del aro va al centro; fuera, al lugar que marcás.
- **Giros más suaves en los cruces de varios puntos.** Los autos ya no hacen quiebres cuando dos calles entran muy cerca una de otra. Los giros imposibles, por ser demasiado cerrados, se sacan si el carril tiene otra salida.
- **El paso de una calle angosta a una ancha es suave:** el cordón va en curva y las líneas pintadas siguen de un lado al otro.

### Nuevo
- **Agregar o quitar carriles solo en un tramo, con transición.** En "Carriles" elegí "Solo el tramo seleccionado, con transición suave" y el largo, de 10 a 80 m. Con el cuchillo (K) cortás la calle justo donde querés que empiece.

### A tener en cuenta
- Un cruce con semáforos los pierde si le entra una calle fuera del centro. El editor te avisa cuando pasa; con Ctrl+Z vuelve como estaba.

## 0.5.6 - 2026-12-23

### Nuevo
- **Onda verde.** Seleccioná una avenida y abrí "Onda verde" en sus propiedades: elegís la velocidad y el sentido, y coordina los semáforos de todos los cruces que siguen derecho.
  - Los cruces quedan con el mismo ciclo y cada uno arranca más tarde según lo que se tarda en llegar.
  - Puede ser de ida, de vuelta o en los dos sentidos. Al terminar te dice cuántos segundos de verde corrido quedaron para cada lado.
- **Recorrido de una línea contra las calles del mapa.** En "Tracks GPS para calcar":
  - Escribís el número de línea, por ejemplo 236, y "Buscar su recorrido" lo trae de OpenStreetMap, de ida y de vuelta. También sirve un archivo GPX, KML o GeoJSON.
  - "Comparar con las calles del mapa" pinta el recorrido: verde donde el colectivo pasa, rojo donde falta la calle y naranja donde va a contramano. Una cruz rosa marca dónde los carriles no se unen.
  - Te da los metros de cada cosa y una lista para ir a cada lugar con un clic.
  - "Construir las calles que faltan" las hace todas con el tipo de calle elegido, en un solo paso para deshacer.

### A tener en cuenta
- Para buscar o comparar un recorrido, el mapa tiene que tener su lugar real puesto (Mapa, Lugar real).
- En los dos sentidos la onda verde es un arreglo: siempre queda menos verde corrido que en un solo sentido.
- La coordinación cuenta con que todos los semáforos empiecen a contar a la misma hora del juego. Falta comprobarlo dentro de OMSI.
- Si después cambiás los tiempos de un cruce, volvé a coordinar la avenida.

## 0.5.5 - 2026-12-23

### Nuevo
- **Lomos de burro y badenes.** Clic derecho sobre la calle, "Lomo de burro o badén acá". Hay tres:
  - **Lomo de burro**, con las franjas amarillas.
  - **Senda peatonal elevada**, plana arriba y con la senda pintada.
  - **Badén**, un tramo hundido de cemento.
  - Sube o baja la calzada misma, no es un dibujo, y los recorridos del tráfico siguen el relieve. La altura va de 3 a 12 cm y se cambia en sus propiedades. Desde ahí también se saca y la calle se vuelve a unir.
- **Calle sin salida.** Clic derecho sobre la calle, "Calle sin salida": el final más cercano se cierra con cordón y vereda, o termina en una rotondita donde el tráfico da la vuelta.
  - El radio de la rotondita se cambia en sus propiedades, de 5 a 20 m. Para un colectivo largo hacen falta unos 13 m.

### A tener en cuenta
- Lo que se siente al pasar por un lomo o un badén depende de OMSI y de la suspensión de cada colectivo. Probalo en el juego y ajustá la altura.
- Cada lomo o badén ocupa 6 m de calle y no entra pegado a un cruce.
- Si después dibujás una calle que cruza el final cerrado, se abre y queda un cruce común.

## 0.5.4 - 2026-12-23

### Nuevo
- **Ochavas.** La vereda corta la esquina en diagonal, como en las ciudades de acá, y el cordón sigue redondeado.
  - Se activan en cada cruce, en sus propiedades, con la medida que quieras (5 m para empezar).
  - "Las mismas esquinas en todos los cruces del mapa" las pone de una vez en los que ya tenías.
  - En el panel de carreteras, "Ochavas en las esquinas" hace que los cruces nuevos ya salgan así. Viene desactivado.
- **Entradas de garaje:** una rampa sobre el cordón y una franja de cemento en la vereda.
  - Clic derecho sobre la calle, del lado del garaje: "Entrada de garaje acá".
  - En la ventana de edificios de una zona, "Entradas de garaje frente a los portones" las pone frente a cada portón de los edificios que hizo el editor. No repite las que ya están.
  - También clic derecho sobre un edificio: "Entrada de garaje frente a su portón".

### A tener en cuenta
- Los edificios de esquina no se recortan con la ochava: si uno la tapa, hay que moverlo.
- La entrada de garaje es un objeto apoyado sobre el cordón. Si después movés o ensanchás la calle, fijate que siga en su lugar.

## 0.5.3 - 2026-12-23

### Nuevo
- **Agregar y quitar carriles con un botón.** Seleccioná una calle y usá "+1" o "−1" de cada lado, a la izquierda o a la derecha. Una calle de ida y vuelta pasa a avenida de dos carriles por mano. También está en el clic derecho, "Carriles".
  - Funciona con cualquier tipo de calle: las de OMSI, las de addons y las tuyas, con boulevard o sin él.
  - El cordón, la vereda y lo que hay sobre ella (postes, paradas, árboles) se corren con el nuevo ancho.
  - Los cruces de las puntas se rehacen solos y conservan semáforos, sendas y demás opciones.
  - Si la calle tiene líneas pintadas, aparece la línea cortada entre los dos carriles.
- **"Seguir pasando los cruces, mientras la calle sea la misma"** cambia toda la avenida de una vez. Sin marcar, solo cambia hasta el próximo cruce para cada lado.
- Si quitás los carriles que agregaste, la calle vuelve a ser la original. Cada cambio se deshace en un paso.

### A tener en cuenta
- Los edificios no se corren: si una vereda ensanchada llega a una casa, hay que moverla a mano.
- Derecha e izquierda son las del sentido en que se dibujó la calle.
- En cada mano queda siempre al menos un carril.

## 0.5.2 - 2026-12-23

### Nuevo
- **Semáforos con modelo propio**, hechos para reemplazar a los chicos de OMSI: columna con brazo sobre la avenida, columna simple junto al cordón, flecha para el giro protegido y semáforo peatonal con las figuras.
- **Se eligen en cada cruce.** Con los semáforos activados, en las propiedades del cruce aparecen:
  - **Modelo:** según la calle (brazo si entran dos carriles o más, columna si entra uno), siempre con brazo, siempre columna, los de OMSI o un objeto tuyo.
  - **Color:** negro, amarillo o gris, con o sin placa negra de borde blanco detrás.
  - **Repetir el semáforo del otro lado del cruce.**
- **"Usar este en todos los cruces del mapa"** cambia de una vez los que ya tenías. Se deshace en un paso.
- Los cruces nuevos toman el último modelo que elegiste.

### Arreglado
- Los semáforos quedaban girados al revés, de espaldas al que llega. Ahora miran al tránsito, también los de OMSI. Los cruces ya hechos se corrigen al rehacerlos o al cambiarles el modelo.

### A tener en cuenta
- Los cruces que ya tenían semáforos conservan los de OMSI hasta que les cambies el modelo.
- Para usar un objeto tuyo tiene que ser un semáforo de OMSI (con `[trafficlight]`): elegilo primero en la herramienta Objetos.

## 0.5.1 - 2026-12-23

### Nuevo
- **El boulevard puede seguir entero por el cruce.** Se activa o desactiva en cada cruce, cuando quieras, también en los que ya tenías hechos: seleccioná el cruce y marcá "El boulevard sigue entero por el cruce", o hacelo con clic derecho.
  - Activado, el pasto y el cordón de la avenida pasan de largo y nadie cruza por encima, tampoco el tráfico: desde la calle lateral solo se dobla a la derecha.
  - Si el cruce tiene paso peatonal sobre la avenida, el boulevard le deja el hueco.
  - Funciona también en dos cruces muy juntos que el editor une en uno: el boulevard se ve de corrido.
  - Se conserva al rehacer o mover el cruce, y se deshace en un paso.
- **"Mantener el boulevard en los cruces"**, en el panel de carreteras: los cruces nuevos ya salen con el boulevard entero. Viene desactivado.

### Arreglado
- En los cruces unidos, los giros hacían un quiebre brusco en avenidas anchas. Ahora son curvas.
- En los cruces unidos, dos carriles ya no doblan a la vez hacia una calle de un solo carril: a la derecha dobla el del cordón y a la izquierda el del medio.

### A tener en cuenta
- Si se cruzan dos avenidas con boulevard, sigue una sola y la elegís vos. La opción automática deja las dos cortadas.
- Si del otro lado del cruce la calle no tiene un boulevard igual, el editor avisa y lo deja cortado.
- Agregar un carril de giro a la izquierda en esa avenida vuelve a cortar el boulevard en ese cruce.
- Los cruces unidos que ya tenías toman los giros nuevos cuando los rehacés.

## 0.5.0 - 2026-12-23

### Nuevo
- **Edificios de una zona**, con botón propio en la barra de arriba. Marcás un rectángulo arrastrando sobre el mapa, buscás qué hay en ese lugar de verdad y los creás todos juntos. Se deshace en un solo paso.
  - **No duplica:** se saltea todo lugar donde ya haya un edificio, tuyo o creado antes. Podés repetir la zona o marcar otra que se pise.
  - **Respeta las calles:** si un edificio se mete un poco en la vereda, se recorta hasta la línea de la calle. Si queda en el medio de la calle, no se pone.
  - **Más edificios:** los contornos salen de Overture Maps, que junta OpenStreetMap, Google Open Buildings, Microsoft y Esri.
  - **Alturas:** usa la medida si existe, si no la que estimó Google desde satélite, y si no una habitual para ese tipo de edificio.
  - **Aspecto de barrio:** casas bajas pegadas a la vereda, techo plano, medianeras, portones, rejas, tanque de agua y locales con persiana y cartel. De noche se prenden ventanas y carteles.
  - Antes de crear nada ves cuántos se van a poner, cuántos se descartan y por qué, con el contorno de cada uno sobre el mapa.
- **Fotos en las paredes.** Clic derecho sobre un edificio, "Fotos en sus paredes…": elegís una cara, cargás tu foto y la acomodás ahí mismo, sin otro programa.
  - Arrastrás para moverla y tirás de los bordes o las esquinas para estirarla a lo ancho o a lo alto. Con la rueda la agrandás o la achicás.
  - También podés escribir las medidas, girarla, espejarla, repetirla o copiarla a las demás caras. El edificio se actualiza solo en el mapa.
  - El original queda guardado: podés cambiar o sacar cada foto cuando quieras.

### A tener en cuenta
- El mapa necesita tener su lugar real puesto (Mapa, Lugar real). Si no lo tiene, la ventana te lleva ahí.
- La primera búsqueda en una región baja unos diez megabytes de alturas. Después quedan guardadas.
- Las fachadas son dibujos con aire de barrio, no las reales de cada casa. Para una real, usá tu foto.
- La foto va plana sobre la pared: conviene sacarla bien de frente.
- Cada zona puede tener hasta 1 km².
- Datos: © OpenStreetMap contributors, Overture Maps Foundation, Microsoft, Google Open Buildings, Esri.

## 0.4.1 - 2026-12-23

### Nuevo
- **Mover los cruces a mano**, inspirado en el mod Node Controller de Cities: Skylines. Elegí un cruce hecho por el editor y aparecen los círculos:
  - **Círculo grande de color:** mueve toda la calle tal como está. Con Ctrl va solo a lo largo y con Mayús solo de costado.
  - **Círculos chicos amarillos:** cada uno mueve una sola esquina, hacia adentro, hacia atrás o hacia el costado. Con doble clic vuelve a su lugar.
  - **Círculo negro:** gira la punta de la calle. Con Mayús va de a 10° y con Ctrl de a 1°.
- **Vista previa mientras arrastrás:** ves los cordones como van a quedar. Si se ponen rojos, no hay lugar y el cruce no cambia. En los cruces unidos se ve solo la calle que movés.
- Las esquinas que moviste se mantienen si rehacés, movés o girás ese cruce.

### Arreglado
- Los autos que doblan siguen derecho hasta la esquina antes de girar, en vez de pasar por arriba del cordón, cuando las calles terminan a distinta distancia.
- Una calle que se une a otra en ángulo cerrado ya no deja un bulto del otro lado.
- Un cruce unido que movés o girás mantiene su forma.

### A tener en cuenta
- Las esquinas movidas se pierden si usás "Rehacer los cruces de esta zona", o si dibujás otra calle encima de un cruce unido.
- Los cruces hechos en el editor de cruces complejos siguen con los círculos azules de antes.

## 0.4.0 - 2026-12-23

### Nuevo
- **Cruces calculados en conjunto.** Si varios cruces se van a tocar, se hace uno solo con la forma de las calles que dibujaste, sin importar el orden ni el ángulo.
- **Rehacer los cruces de esta zona.** Clic derecho sobre una calle o un cruce: rearma todos juntos los que hizo el editor a menos de 60 m. Se deshace en un solo paso.
- **Vista previa de los cruces** mientras dibujás: círculo verde si el cruce queda solo, amarillo si se junta con otros.
- **Modos de dibujo de calles:** recta, curva simple, curva compleja, manzanas y reemplazar.
- **Calles paralelas:** una segunda calle al lado de la que dibujás.
- **Rotondas ovaladas** (Carreteras > Rotonda > Ovalada): clic en el centro, en la punta y en el costado.
- **"Hacer un cruce aquí"** también une tres o más calles que terminan en un mismo lugar, alarga la que queda corta hasta 12 m y, si no puede hacer el cruce, dice por qué.

### Arreglado
- Dos calles muy juntas que llegan a una rotonda o a una curva cerrada ya no hacen un cruce que corta por adentro de la curva.
- Una calle que cruza otras dos un poco desfasadas las une a las dos en un solo cruce.
- "Hacer un cruce aquí" encuentra las calles largas que pasan por el clic.

### Cambiado
- El editor busca las actualizaciones en los releases de OpenAgus. Antes miraba los del openMapper original, que te habría reemplazado esta versión por una sin estos cambios.

### A tener en cuenta
- Los cruces unidos no tienen sendas peatonales, semáforos, líneas pintadas ni caminos para peatones.
- Rehacer una zona borra los semáforos y los ajustes de los cruces anteriores.
