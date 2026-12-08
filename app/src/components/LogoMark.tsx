// Destino Downloader — ícone oficial (arte enviada pelo Prof. Me. André Gonzaga Aires): máscara
// metálica com energia verde e o botão de download. Os tamanhos pequenos (barra de título,
// bandeja) usam a versão de 32 px, já preparada com mais nitidez.

import icon128 from "../assets/destino-icone-128.png";
import icon32 from "../assets/destino-icone-32.png";

export function LogoMark({ size = 22 }: { size?: number; glass?: "white" | "indigo" }) {
  return <img className="logo-mark" src={size <= 32 ? icon32 : icon128} width={size} height={size} alt="" aria-hidden="true" draggable={false} />;
}

/** Ícone no quadradinho escuro (cartões, boas-vindas). */
export function BrandTile({ size = 28 }: { size?: number }) {
  return (
    <span className="brand-tile" style={{ width: size, height: size, borderRadius: size * 0.24 }}>
      <LogoMark size={size} />
    </span>
  );
}
