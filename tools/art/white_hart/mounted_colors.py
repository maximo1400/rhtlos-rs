from knight_colors import C, KIND, palette, shade, surface

palette('silk','733312','e79013','ffdf64')
palette('ink','070920','142145','354477')
palette('bay','1a0e17','63311d','bd7341')
palette('hoof mane','0c0a17','251920','604237')
KIND.update(mane='hair', hoof='leather', bay='leather', ink='print')


def contact_shade(depth, visible, scale):
    """Shade nearby folds without projecting a halo across gaps in depth."""
    import numpy as np

    radius = 2*scale
    padded = np.pad(np.where(visible, depth, -np.inf), radius, constant_values=-np.inf)
    h, w = depth.shape
    shade = np.zeros_like(depth)
    edge = np.zeros_like(depth)
    for distance, weight in ((.5, .19), (1, .14), (2, .08)):
        for angle in np.arange(8)*(np.pi/4):
            x = radius + round(scale*distance*np.cos(angle))
            y = radius + round(scale*distance*np.sin(angle))
            gap = padded[y:y+h, x:x+w] - depth
            # A distant foreground object cannot cast a contact shadow here.
            near = np.clip((6-gap)/3, 0, 1)
            shade += weight/8 * near * np.clip(gap/distance-.5, 0, 1)
            if distance == .5:
                edge = np.maximum(edge, .26*near*np.clip((gap-1.5)/2, 0, 1))
    return shade, edge
