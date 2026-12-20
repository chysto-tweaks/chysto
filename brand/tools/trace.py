import sys, cv2, numpy as np
img = cv2.imread(sys.argv[1])
print(img.shape)
b, g, r = cv2.split(img.astype(int))
mask = ((g > 150) & (r > 120) & (b < 140)).astype(np.uint8) * 255
cs, _ = cv2.findContours(mask, cv2.RETR_CCOMP, cv2.CHAIN_APPROX_NONE)
for i, c in enumerate(cs):
    a = cv2.contourArea(c)
    if a < 500: continue
    ap = cv2.approxPolyDP(c, 3.0, True).reshape(-1, 2)
    print(i, 'area', int(a), 'n', len(ap))
    print(' '.join(f'{x},{y}' for x, y in ap))
